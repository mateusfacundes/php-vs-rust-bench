<?php

namespace App\Bench;

/**
 * Agrega os pedidos do período em PHP puro (de propósito, fora do SQL):
 * é o cenário em que o custo da linguagem aparece.
 *
 * As regras são idênticas às da API Rust (handlers.rs), inclusive o
 * percentil nearest-rank com aritmética inteira, pra que as duas
 * respostas sejam byte a byte equivalentes (ver scripts/parity-check.sh).
 */
final class SummaryAggregator
{
    /**
     * @param  iterable<object{customer_id:int,status:string,total_cents:int,created_at:string}>  $rows
     */
    public static function aggregate(iterable $rows, string $from, string $to): array
    {
        $count = 0;
        $revenue = 0;
        $totals = [];
        $byStatus = [];
        $byMonth = [];
        $byCustomer = [];

        foreach ($rows as $r) {
            $count++;
            $total = $r->total_cents;
            $status = $r->status;

            $byStatus[$status] ??= ['orders' => 0, 'revenue_cents' => 0];
            $byStatus[$status]['orders']++;
            $byStatus[$status]['revenue_cents'] += $total;

            if ($status === 'canceled') {
                continue;
            }

            $revenue += $total;
            $totals[] = $total;

            $month = substr($r->created_at, 0, 7);
            $byMonth[$month] ??= ['orders' => 0, 'revenue_cents' => 0];
            $byMonth[$month]['orders']++;
            $byMonth[$month]['revenue_cents'] += $total;

            $byCustomer[$r->customer_id] ??= ['orders' => 0, 'revenue_cents' => 0];
            $byCustomer[$r->customer_id]['orders']++;
            $byCustomer[$r->customer_id]['revenue_cents'] += $total;
        }

        sort($totals, SORT_NUMERIC);
        ksort($byStatus);
        ksort($byMonth);
        $billable = count($totals);

        $top = [];
        foreach ($byCustomer as $id => $b) {
            $top[] = ['customer_id' => $id, 'orders' => $b['orders'], 'revenue_cents' => $b['revenue_cents']];
        }
        usort($top, fn ($a, $b) => [$b['revenue_cents'], $a['customer_id']] <=> [$a['revenue_cents'], $b['customer_id']]);

        $months = [];
        foreach ($byMonth as $month => $b) {
            $months[] = ['month' => $month, 'orders' => $b['orders'], 'revenue_cents' => $b['revenue_cents']];
        }

        return [
            'from' => $from,
            'to' => $to,
            'orders' => $count,
            'billable_orders' => $billable,
            'revenue_cents' => $revenue,
            'avg_ticket_cents' => $billable > 0 ? intdiv($revenue, $billable) : 0,
            'percentiles' => [
                'p50' => self::percentile($totals, 50),
                'p90' => self::percentile($totals, 90),
                'p99' => self::percentile($totals, 99),
            ],
            'by_status' => $byStatus ?: new \stdClass,
            'by_month' => $months,
            'top_customers' => array_slice($top, 0, 10),
        ];
    }

    /** Percentil nearest-rank, só com aritmética inteira (idêntico ao Rust). */
    private static function percentile(array $sorted, int $p): int
    {
        $n = count($sorted);
        if ($n === 0) {
            return 0;
        }
        $rank = max(intdiv($p * $n + 99, 100), 1);

        return $sorted[$rank - 1];
    }
}
