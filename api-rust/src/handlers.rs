use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;

use crate::AppState;

const PER_PAGE: u32 = 50;
const MAX_PAGE: u32 = 20_000;
const MAX_EXPORT: u32 = 1_000_000;

// ---------------------------------------------------------------- erros

pub enum AppError {
    NotFound,
    BadRequest(&'static str),
    Db(sqlx::Error),
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Db(e)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            AppError::NotFound => (StatusCode::NOT_FOUND, "Order not found".to_string()),
            AppError::BadRequest(m) => (StatusCode::UNPROCESSABLE_ENTITY, m.to_string()),
            AppError::Db(e) => {
                eprintln!("db error: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Server Error".to_string())
            }
        };
        (status, Json(json!({ "message": msg }))).into_response()
    }
}

type AppResult<T> = Result<T, AppError>;

fn fmt_datetime<S: Serializer>(dt: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&dt.format("%Y-%m-%d %H:%M:%S"))
}

// ---------------------------------------------------------------- /health

pub async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "runtime": "rust" }))
}

// ---------------------------------------------------------------- GET /api/orders/{id}

#[derive(sqlx::FromRow)]
struct OrderRow {
    id: u32,
    status: String,
    total_cents: u32,
    created_at: NaiveDateTime,
    customer_id: u32,
    customer_name: String,
    customer_email: String,
    customer_city: String,
}

#[derive(Serialize, sqlx::FromRow)]
struct ItemRow {
    product_id: u32,
    product_name: String,
    quantity: u8,
    unit_price_cents: u32,
}

#[derive(Serialize)]
struct CustomerOut {
    id: u32,
    name: String,
    email: String,
    city: String,
}

#[derive(Serialize)]
pub struct OrderOut {
    id: u32,
    status: String,
    total_cents: u32,
    #[serde(serialize_with = "fmt_datetime")]
    created_at: NaiveDateTime,
    customer: CustomerOut,
    items: Vec<ItemRow>,
}

pub async fn order_show(State(st): State<AppState>, Path(id): Path<u32>) -> AppResult<Json<OrderOut>> {
    let order: OrderRow = sqlx::query_as(
        "SELECT o.id, o.status, o.total_cents, o.created_at,
                c.id AS customer_id, c.name AS customer_name, c.email AS customer_email, c.city AS customer_city
         FROM orders o
         JOIN customers c ON c.id = o.customer_id
         WHERE o.id = ?",
    )
    .bind(id)
    .fetch_optional(&st.pool)
    .await?
    .ok_or(AppError::NotFound)?;

    let items: Vec<ItemRow> = sqlx::query_as(
        "SELECT i.product_id, p.name AS product_name, i.quantity, i.unit_price_cents
         FROM order_items i
         JOIN products p ON p.id = i.product_id
         WHERE i.order_id = ?
         ORDER BY i.id",
    )
    .bind(id)
    .fetch_all(&st.pool)
    .await?;

    Ok(Json(OrderOut {
        id: order.id,
        status: order.status,
        total_cents: order.total_cents,
        created_at: order.created_at,
        customer: CustomerOut {
            id: order.customer_id,
            name: order.customer_name,
            email: order.customer_email,
            city: order.customer_city,
        },
        items,
    }))
}

// ---------------------------------------------------------------- GET /api/orders?page=N

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<u32>,
}

#[derive(Serialize, sqlx::FromRow)]
struct ListRow {
    id: u32,
    status: String,
    total_cents: u32,
    #[serde(serialize_with = "fmt_datetime")]
    created_at: NaiveDateTime,
    customer_name: String,
}

#[derive(Serialize)]
pub struct ListOut {
    page: u32,
    per_page: u32,
    data: Vec<ListRow>,
}

pub async fn order_list(State(st): State<AppState>, Query(q): Query<PageQuery>) -> AppResult<Json<ListOut>> {
    let page = q.page.unwrap_or(1).clamp(1, MAX_PAGE);
    let data: Vec<ListRow> = sqlx::query_as(
        "SELECT o.id, o.status, o.total_cents, o.created_at, c.name AS customer_name
         FROM orders o
         JOIN customers c ON c.id = o.customer_id
         ORDER BY o.id DESC
         LIMIT ? OFFSET ?",
    )
    .bind(PER_PAGE)
    .bind((page - 1) * PER_PAGE)
    .fetch_all(&st.pool)
    .await?;

    Ok(Json(ListOut { page, per_page: PER_PAGE, data }))
}

// ---------------------------------------------------------------- GET /api/reports/summary
// Puxa ~100k pedidos do período e agrega NA APLICAÇÃO (não no SQL) de propósito:
// é o cenário em que o custo da linguagem aparece.

#[derive(Deserialize)]
pub struct SummaryQuery {
    from: Option<String>,
    to: Option<String>,
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    customer_id: u32,
    status: String,
    total_cents: u32,
    created_at: NaiveDateTime,
}

#[derive(Serialize, Default)]
struct Bucket {
    orders: u64,
    revenue_cents: u64,
}

#[derive(Serialize)]
struct MonthOut {
    month: String,
    orders: u64,
    revenue_cents: u64,
}

#[derive(Serialize)]
struct TopCustomer {
    customer_id: u32,
    orders: u64,
    revenue_cents: u64,
}

#[derive(Serialize)]
struct Percentiles {
    p50: u64,
    p90: u64,
    p99: u64,
}

#[derive(Serialize)]
pub struct SummaryOut {
    from: String,
    to: String,
    orders: u64,
    billable_orders: u64,
    revenue_cents: u64,
    avg_ticket_cents: u64,
    percentiles: Percentiles,
    by_status: BTreeMap<String, Bucket>,
    by_month: Vec<MonthOut>,
    top_customers: Vec<TopCustomer>,
}

/// Percentil pelo método nearest-rank, só com aritmética inteira (idêntico no PHP).
fn percentile(sorted: &[u64], p: u64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let n = sorted.len() as u64;
    let rank = (p * n).div_ceil(100).max(1);
    sorted[(rank - 1) as usize]
}

fn parse_date(v: Option<&str>, default: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(v.unwrap_or(default), "%Y-%m-%d").map_err(|_| AppError::BadRequest("Invalid date"))
}

pub async fn summary(State(st): State<AppState>, Query(q): Query<SummaryQuery>) -> AppResult<Json<SummaryOut>> {
    let from = parse_date(q.from.as_deref(), "2024-01-01")?;
    let to = parse_date(q.to.as_deref(), "2024-07-01")?;

    let rows: Vec<SummaryRow> = sqlx::query_as(
        "SELECT customer_id, status, total_cents, created_at
         FROM orders
         WHERE created_at >= ? AND created_at < ?",
    )
    .bind(from.and_hms_opt(0, 0, 0).unwrap())
    .bind(to.and_hms_opt(0, 0, 0).unwrap())
    .fetch_all(&st.pool)
    .await?;

    let mut by_status: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut by_month: BTreeMap<(i32, u32), Bucket> = BTreeMap::new();
    let mut by_customer: HashMap<u32, Bucket> = HashMap::new();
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

    let mut top: Vec<TopCustomer> = by_customer
        .into_iter()
        .map(|(id, b)| TopCustomer { customer_id: id, orders: b.orders, revenue_cents: b.revenue_cents })
        .collect();
    top.sort_unstable_by(|a, b| b.revenue_cents.cmp(&a.revenue_cents).then(a.customer_id.cmp(&b.customer_id)));
    top.truncate(10);

    Ok(Json(SummaryOut {
        from: from.format("%Y-%m-%d").to_string(),
        to: to.format("%Y-%m-%d").to_string(),
        orders: rows.len() as u64,
        billable_orders: billable,
        revenue_cents: revenue,
        avg_ticket_cents: if billable > 0 { revenue / billable } else { 0 },
        percentiles: Percentiles {
            p50: percentile(&totals, 50),
            p90: percentile(&totals, 90),
            p99: percentile(&totals, 99),
        },
        by_status,
        by_month: by_month
            .into_iter()
            .map(|((y, m), b)| MonthOut { month: format!("{y:04}-{m:02}"), orders: b.orders, revenue_cents: b.revenue_cents })
            .collect(),
        top_customers: top,
    }))
}

// ---------------------------------------------------------------- GET /api/export.csv?limit=N
// Streaming de verdade: as linhas saem do MySQL e vão pro cliente em blocos de ~64KB,
// sem carregar o resultado inteiro em memória.

#[derive(Deserialize)]
pub struct ExportQuery {
    limit: Option<u32>,
}

#[derive(sqlx::FromRow)]
struct ExportRow {
    id: u32,
    customer_id: u32,
    status: String,
    total_cents: u32,
    created_at: NaiveDateTime,
}

pub async fn export_csv(State(st): State<AppState>, Query(q): Query<ExportQuery>) -> Response {
    let limit = q.limit.unwrap_or(MAX_EXPORT).clamp(1, MAX_EXPORT);
    let pool = st.pool.clone();

    let stream = async_stream::try_stream! {
        let mut rows = sqlx::query_as::<_, ExportRow>(
            "SELECT id, customer_id, status, total_cents, created_at FROM orders ORDER BY id LIMIT ?",
        )
        .bind(limit)
        .fetch(&pool);

        let mut buf = String::with_capacity(70_000);
        buf.push_str("id,customer_id,status,total_cents,created_at\n");

        while let Some(r) = rows.try_next().await? {
            let _ = writeln!(
                buf,
                "{},{},{},{},{}",
                r.id, r.customer_id, r.status, r.total_cents, r.created_at.format("%Y-%m-%d %H:%M:%S")
            );
            if buf.len() >= 65_536 {
                yield Bytes::from(std::mem::replace(&mut buf, String::with_capacity(70_000)));
            }
        }
        if !buf.is_empty() {
            yield Bytes::from(buf);
        }
    };

    (
        [(header::CONTENT_TYPE, "text/csv; charset=UTF-8")],
        Body::from_stream::<_>(stream.map_err(|e: sqlx::Error| e)),
    )
        .into_response()
}
