<?php

namespace App\Http\Controllers;

use App\Bench\SummaryAggregator;
use App\Models\Order;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Symfony\Component\HttpFoundation\StreamedResponse;

/**
 * Endpoints do benchmark. Contrato idêntico ao da API Rust (api-rust/src/handlers.rs).
 * Usa Query Builder (o que um dev Laravel escreveria no dia a dia), não SQL "otimizado à mão".
 */
final class BenchController
{
    private const PER_PAGE = 50;

    private const MAX_PAGE = 20_000;

    private const MAX_EXPORT = 1_000_000;

    private function json(mixed $data, int $status = 200): JsonResponse
    {
        // Sem escapar unicode/barras: o payload fica do mesmo tamanho que o do Rust.
        return response()->json($data, $status, [], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    }

    /** GET /api/orders/{id} — busca por chave primária (cenário em que o banco domina). */
    public function show(int $id): JsonResponse
    {
        $order = DB::table('orders as o')
            ->join('customers as c', 'c.id', '=', 'o.customer_id')
            ->where('o.id', $id)
            ->first([
                'o.id', 'o.status', 'o.total_cents', 'o.created_at',
                'c.id as customer_id', 'c.name as customer_name', 'c.email as customer_email', 'c.city as customer_city',
            ]);

        if ($order === null) {
            return $this->json(['message' => 'Order not found'], 404);
        }

        $items = DB::table('order_items as i')
            ->join('products as p', 'p.id', '=', 'i.product_id')
            ->where('i.order_id', $id)
            ->orderBy('i.id')
            ->get(['i.product_id', 'p.name as product_name', 'i.quantity', 'i.unit_price_cents']);

        return $this->json([
            'id' => $order->id,
            'status' => $order->status,
            'total_cents' => $order->total_cents,
            'created_at' => $order->created_at,
            'customer' => [
                'id' => $order->customer_id,
                'name' => $order->customer_name,
                'email' => $order->customer_email,
                'city' => $order->customer_city,
            ],
            'items' => $items,
        ]);
    }

    /** GET /api/orders?page=N — listagem paginada com join. */
    public function index(Request $request): JsonResponse
    {
        $page = $this->page($request);

        $data = DB::table('orders as o')
            ->join('customers as c', 'c.id', '=', 'o.customer_id')
            ->orderByDesc('o.id')
            ->limit(self::PER_PAGE)
            ->offset(($page - 1) * self::PER_PAGE)
            ->get(['o.id', 'o.status', 'o.total_cents', 'o.created_at', 'c.name as customer_name']);

        return $this->json(['page' => $page, 'per_page' => self::PER_PAGE, 'data' => $data]);
    }

    /** GET /api/eloquent/orders?page=N — mesma resposta, escrita do jeito "Eloquent". */
    public function eloquentIndex(Request $request): JsonResponse
    {
        $page = $this->page($request);

        $data = Order::query()
            ->with('customer:id,name')
            ->orderByDesc('id')
            ->forPage($page, self::PER_PAGE)
            ->get(['id', 'customer_id', 'status', 'total_cents', 'created_at'])
            ->map(fn (Order $o) => [
                'id' => $o->id,
                'status' => $o->status,
                'total_cents' => $o->total_cents,
                'created_at' => $o->created_at->format('Y-m-d H:i:s'),
                'customer_name' => $o->customer->name,
            ]);

        return $this->json(['page' => $page, 'per_page' => self::PER_PAGE, 'data' => $data]);
    }

    /** GET /api/reports/summary?from=Y-m-d&to=Y-m-d — ~100k linhas agregadas na aplicação. */
    public function summary(Request $request): JsonResponse
    {
        $from = $this->date($request->query('from', '2024-01-01'));
        $to = $this->date($request->query('to', '2024-07-01'));

        if ($from === null || $to === null) {
            return $this->json(['message' => 'Invalid date'], 422);
        }

        $rows = DB::table('orders')
            ->where('created_at', '>=', "$from 00:00:00")
            ->where('created_at', '<', "$to 00:00:00")
            ->get(['customer_id', 'status', 'total_cents', 'created_at']);

        return $this->json(SummaryAggregator::aggregate($rows, $from, $to));
    }

    /**
     * GET /api/export.csv?limit=N — streaming de até 1M de linhas.
     * Query "unbuffered" pra não carregar o resultado inteiro na memória do PHP.
     */
    public function export(Request $request): StreamedResponse
    {
        $limit = min(max((int) $request->query('limit', self::MAX_EXPORT), 1), self::MAX_EXPORT);

        return response()->stream(function () use ($limit) {
            $pdo = DB::connection()->getPdo();
            $pdo->setAttribute(\Pdo\Mysql::ATTR_USE_BUFFERED_QUERY, false);
            $stmt = null;

            try {
                $stmt = $pdo->prepare('SELECT id, customer_id, status, total_cents, created_at FROM orders ORDER BY id LIMIT ?');
                $stmt->bindValue(1, $limit, \PDO::PARAM_INT);
                $stmt->execute();

                $buf = "id,customer_id,status,total_cents,created_at\n";
                while (($row = $stmt->fetch(\PDO::FETCH_NUM)) !== false) {
                    $buf .= implode(',', $row)."\n";
                    if (strlen($buf) >= 65536) {
                        echo $buf;
                        flush();
                        $buf = '';
                    }
                }
                echo $buf;
                flush();
            } finally {
                // Essencial no Octane: a conexão é reaproveitada entre requisições.
                $stmt?->closeCursor();
                $pdo->setAttribute(\Pdo\Mysql::ATTR_USE_BUFFERED_QUERY, true);
            }
        }, 200, [
            'Content-Type' => 'text/csv; charset=UTF-8',
            'X-Accel-Buffering' => 'no',
        ]);
    }

    private function page(Request $request): int
    {
        return min(max((int) $request->query('page', 1), 1), self::MAX_PAGE);
    }

    private function date(mixed $value): ?string
    {
        if (! is_string($value) || ! preg_match('/^(\d{4})-(\d{2})-(\d{2})$/', $value, $m)) {
            return null;
        }

        return checkdate((int) $m[2], (int) $m[3], (int) $m[1]) ? $value : null;
    }
}
