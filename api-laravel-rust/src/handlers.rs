//! Endpoints do benchmark. Contrato idêntico ao das outras APIs.
//! Usa o Query Builder do Laravel (o equivalente ao `DB::table()` da API PHP).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use laravel::db::{self, col};
use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::civil::{Date, DateTime};
use serde::{Serialize, Serializer};
use serde_json::json;

const PER_PAGE: u64 = 50;
const MAX_PAGE: u64 = 20_000;
const MAX_EXPORT: u32 = 1_000_000;

fn fmt_datetime<S: Serializer>(dt: &DateTime, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&dt.strftime("%Y-%m-%d %H:%M:%S"))
}

fn message(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "message": msg }))).into_response()
}

// ---------------------------------------------------------------- GET /api/orders/{id}

#[derive(db::FromRow)]
struct OrderRow {
    id: i64,
    status: String,
    total_cents: i64,
    created_at: DateTime,
    customer_id: i64,
    customer_name: String,
    customer_email: String,
    customer_city: String,
}

#[derive(db::FromRow, Serialize)]
struct ItemRow {
    product_id: i64,
    product_name: String,
    quantity: i64,
    unit_price_cents: i64,
}

pub async fn show(Params(id): Params<u32>) -> laravel::Result<Response> {
    let order: Option<OrderRow> = db::table("orders as o")
        .join("customers as c", col("c.id").eq(col("o.customer_id")))
        .filter(col("o.id").eq(id))
        .select([
            "o.id", "o.status", "o.total_cents", "o.created_at",
            "c.id as customer_id", "c.name as customer_name", "c.email as customer_email", "c.city as customer_city",
        ])
        .first()
        .await?;

    let Some(order) = order else {
        return Ok(message(StatusCode::NOT_FOUND, "Order not found"));
    };

    let items: Vec<ItemRow> = db::table("order_items as i")
        .join("products as p", col("p.id").eq(col("i.product_id")))
        .filter(col("i.order_id").eq(id))
        .order_by("i.id")
        .select(["i.product_id", "p.name as product_name", "i.quantity", "i.unit_price_cents"])
        .get()
        .await?;

    Ok(Json(json!({
        "id": order.id,
        "status": order.status,
        "total_cents": order.total_cents,
        "created_at": order.created_at.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        "customer": {
            "id": order.customer_id,
            "name": order.customer_name,
            "email": order.customer_email,
            "city": order.customer_city,
        },
        "items": items,
    }))
    .into_response())
}

// ---------------------------------------------------------------- GET /api/orders?page=N

#[laravel::query]
pub struct PageQuery {
    #[default = 1]
    page: u64,
}

#[derive(db::FromRow, Serialize)]
struct ListRow {
    id: i64,
    status: String,
    total_cents: i64,
    #[serde(serialize_with = "fmt_datetime")]
    created_at: DateTime,
    customer_name: String,
}

pub async fn index(Query(q): Query<PageQuery>) -> laravel::Result<Json<serde_json::Value>> {
    let page = q.page.clamp(1, MAX_PAGE);

    let data: Vec<ListRow> = db::table("orders as o")
        .join("customers as c", col("c.id").eq(col("o.customer_id")))
        .order_by(col("o.id").desc())
        .limit(PER_PAGE)
        .offset((page - 1) * PER_PAGE)
        .select(["o.id", "o.status", "o.total_cents", "o.created_at", "c.name as customer_name"])
        .get()
        .await?;

    Ok(Json(json!({ "page": page, "per_page": PER_PAGE, "data": data })))
}

// ---------------------------------------------------------------- GET /api/reports/summary
// Puxa ~100k pedidos do período e agrega NA APLICAÇÃO (não no SQL), como as outras APIs.

#[laravel::query]
pub struct SummaryQuery {
    from: Option<String>,
    to: Option<String>,
}

#[derive(db::FromRow)]
struct SummaryRow {
    customer_id: i64,
    status: String,
    total_cents: i64,
    created_at: DateTime,
}

#[derive(Serialize, Default)]
struct Bucket {
    orders: u64,
    revenue_cents: u64,
}

/// Percentil nearest-rank, só com aritmética inteira (idêntico ao PHP e ao Rust).
fn percentile(sorted: &[u64], p: u64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (p * sorted.len() as u64).div_ceil(100).max(1);
    sorted[(rank - 1) as usize]
}

/// Aceita só AAAA-MM-DD, como as outras APIs.
fn parse_date(v: Option<String>, default: &str) -> Option<String> {
    let v = v.unwrap_or_else(|| default.to_owned());
    (v.len() == 10 && v.parse::<Date>().is_ok()).then_some(v)
}

pub async fn summary(Query(q): Query<SummaryQuery>) -> laravel::Result<Response> {
    let (Some(from), Some(to)) = (parse_date(q.from, "2024-01-01"), parse_date(q.to, "2024-07-01")) else {
        return Ok(message(StatusCode::UNPROCESSABLE_ENTITY, "Invalid date"));
    };

    let rows: Vec<SummaryRow> = db::table("orders")
        .filter(col("created_at").ge(format!("{from} 00:00:00")) & col("created_at").lt(format!("{to} 00:00:00")))
        .select(["customer_id", "status", "total_cents", "created_at"])
        .get()
        .await?;

    let mut by_status: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut by_month: BTreeMap<(i16, i8), Bucket> = BTreeMap::new();
    let mut by_customer: HashMap<i64, Bucket> = HashMap::new();
    let mut totals: Vec<u64> = Vec::with_capacity(rows.len());
    let mut revenue: u64 = 0;

    for r in &rows {
        let total = r.total_cents as u64;

        let s = by_status.entry(r.status.clone()).or_default();
        s.orders += 1;
        s.revenue_cents += total;

        if r.status == "canceled" {
            continue;
        }

        revenue += total;
        totals.push(total);

        let m = by_month.entry((r.created_at.year(), r.created_at.month())).or_default();
        m.orders += 1;
        m.revenue_cents += total;

        let c = by_customer.entry(r.customer_id).or_default();
        c.orders += 1;
        c.revenue_cents += total;
    }

    totals.sort_unstable();
    let billable = totals.len() as u64;

    let mut top: Vec<(i64, Bucket)> = by_customer.into_iter().collect();
    top.sort_unstable_by(|(ia, a), (ib, b)| b.revenue_cents.cmp(&a.revenue_cents).then(ia.cmp(ib)));
    top.truncate(10);

    Ok(Json(json!({
        "from": from,
        "to": to,
        "orders": rows.len(),
        "billable_orders": billable,
        "revenue_cents": revenue,
        "avg_ticket_cents": if billable > 0 { revenue / billable } else { 0 },
        "percentiles": {
            "p50": percentile(&totals, 50),
            "p90": percentile(&totals, 90),
            "p99": percentile(&totals, 99),
        },
        "by_status": by_status,
        "by_month": by_month.into_iter().map(|((y, m), b)| json!({
            "month": format!("{y:04}-{m:02}"), "orders": b.orders, "revenue_cents": b.revenue_cents,
        })).collect::<Vec<_>>(),
        "top_customers": top.into_iter().map(|(id, b)| json!({
            "customer_id": id, "orders": b.orders, "revenue_cents": b.revenue_cents,
        })).collect::<Vec<_>>(),
    }))
    .into_response())
}

// ---------------------------------------------------------------- GET /api/export.csv?limit=N
// Streaming: as linhas saem do MySQL e vão pro cliente em blocos de ~64KB.

#[laravel::query]
pub struct ExportQuery {
    #[default = 1_000_000]
    limit: u32,
}

#[derive(db::FromRow)]
struct ExportRow {
    id: i64,
    customer_id: i64,
    status: String,
    total_cents: i64,
    created_at: DateTime,
}

pub async fn export(Query(q): Query<ExportQuery>) -> Streamed {
    let limit = q.limit.clamp(1, MAX_EXPORT);

    Streamed::channel(async move |sender| {
        let mut rows = db::query!("SELECT id, customer_id, status, total_cents, created_at FROM orders ORDER BY id LIMIT {limit}")
            .cursor_as::<ExportRow>();

        let mut buf = String::with_capacity(70_000);
        buf.push_str("id,customer_id,status,total_cents,created_at\n");

        while let Some(r) = rows.try_next().await? {
            let _ = writeln!(
                buf,
                "{},{},{},{},{}",
                r.id, r.customer_id, r.status, r.total_cents, r.created_at.strftime("%Y-%m-%d %H:%M:%S")
            );
            if buf.len() >= 65_536 {
                sender.send(std::mem::replace(&mut buf, String::with_capacity(70_000))).await?;
            }
        }
        if !buf.is_empty() {
            sender.send(buf).await?;
        }
        Ok(())
    })
    .content_type("text/csv; charset=UTF-8")
}
