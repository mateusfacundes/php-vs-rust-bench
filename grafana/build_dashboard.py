"""Gera grafana/dashboards/php-vs-rust.json. Rode de novo se mudar algo: python3 grafana/build_dashboard.py"""

import json
from pathlib import Path

DS = {"type": "prometheus", "uid": "prometheus"}
T = 'test=~"$test"'
APIS = 'target=~"php-fpm|octane|laravel-rust|rust"'

# Paleta validada (dataviz, tema escuro do Grafana, todas as combinações de par passam CVD).
COLORS = {"php-fpm": "#338ced", "octane": "#00a888", "laravel-rust": "#f0b429", "rust": "#e76624", "mysql": "#8e8e8e"}


def color_overrides():
    return [
        {
            "matcher": {"id": "byRegexp", "options": f"^{name}( .*)?$"},
            "properties": [{"id": "color", "value": {"mode": "fixed", "fixedColor": hex_}}],
        }
        for name, hex_ in COLORS.items()
    ]


def target(expr, legend="{{target}}", ref="A", instant=False):
    t = {"datasource": DS, "expr": expr, "legendFormat": legend, "refId": ref}
    if instant:
        t.update({"instant": True, "range": False})
    return t


_next_id = iter(range(1, 100))


def stat(title, desc, targets, unit, calc, x, y, w=6, h=6, decimals=None):
    defaults = {"unit": unit, "color": {"mode": "fixed", "fixedColor": "text"}}
    if decimals is not None:
        defaults["decimals"] = decimals
    return {
        "id": next(_next_id),
        "type": "stat",
        "title": title,
        "description": desc,
        "datasource": DS,
        "gridPos": {"x": x, "y": y, "w": w, "h": h},
        "targets": targets,
        "fieldConfig": {"defaults": defaults, "overrides": color_overrides()},
        "options": {
            "reduceOptions": {"calcs": [calc], "fields": "", "values": False},
            "orientation": "vertical",
            "textMode": "value_and_name",
            "colorMode": "background_solid",
            "graphMode": "none",
            "justifyMode": "center",
            "wideLayout": True,
            "showPercentChange": False,
        },
    }


def series(title, desc, targets, unit, x, y, w=12, h=9, extra_overrides=(), min_zero=True, decimals=None):
    defaults = {
        "unit": unit,
        "color": {"mode": "palette-classic"},
        "custom": {
            "drawStyle": "line",
            "lineWidth": 2,
            "fillOpacity": 0,
            "showPoints": "never",
            "spanNulls": False,
            "axisSoftMin": 0 if min_zero else None,
            "lineInterpolation": "smooth",
        },
    }
    if decimals is not None:
        defaults["decimals"] = decimals
    return {
        "id": next(_next_id),
        "type": "timeseries",
        "title": title,
        "description": desc,
        "datasource": DS,
        "gridPos": {"x": x, "y": y, "w": w, "h": h},
        "targets": targets,
        "fieldConfig": {"defaults": defaults, "overrides": color_overrides() + list(extra_overrides)},
        "options": {
            "legend": {"displayMode": "list", "placement": "bottom", "showLegend": True},
            "tooltip": {"mode": "multi", "sort": "desc"},
        },
    }


rps = f"sum by (target) (rate(k6_http_reqs_total{{{T}}}[$__rate_interval]))"
errors = (
    f'sum by (target) (rate(k6_http_reqs_total{{{T},expected_response="false"}}[$__rate_interval]))'
    f" / sum by (target) (rate(k6_http_reqs_total{{{T}}}[$__rate_interval]))"
)
errors_range = (
    f'(sum by (target) (increase(k6_http_reqs_total{{{T},expected_response="false"}}[$__range]))'
    f" or sum by (target) (increase(k6_http_reqs_total{{{T}}}[$__range])) * 0)"
    f" / sum by (target) (increase(k6_http_reqs_total{{{T}}}[$__range]))"
)
# Gauges enviados por remote write não "somem" quando o teste acaba; o "and" mostra VUs só enquanto há tráfego.
vus = f"sum by (target) (k6_vus{{{T}}}) and on (target) ({rps} > 0)"

dashed_p50 = {
    "matcher": {"id": "byRegexp", "options": ".* p50$"},
    "properties": [{"id": "custom.lineStyle", "value": {"fill": "dash", "dash": [8, 8]}}],
}

panels = [
    stat(
        "Pico de requisições/s",
        "Maior throughput sustentado no período selecionado.",
        [target(rps)],
        "reqps",
        "max",
        0,
        0,
        decimals=0,
    ),
    stat(
        "Latência p99",
        "99% das requisições do período responderam abaixo deste tempo.",
        [target(f"histogram_quantile(0.99, sum by (target) (increase(k6_http_req_duration_seconds{{{T}}}[$__range])))", instant=True)],
        "s",
        "lastNotNull",
        6,
        0,
    ),
    stat(
        "Pico de memória",
        "Maior uso de RAM de cada API no período (como no docker stats).",
        [target(f"max_over_time(bench_container_memory_bytes{{{APIS}}}[$__range])", instant=True)],
        "bytes",
        "lastNotNull",
        12,
        0,
        decimals=0,
    ),
    stat(
        "Taxa de erro",
        "Requisições com status diferente de 2xx/3xx ou timeout.",
        [target(errors_range, instant=True)],
        "percentunit",
        "lastNotNull",
        18,
        0,
        decimals=2,
    ),
    series("Requisições por segundo", "Throughput medido pelo k6.", [target(rps)], "reqps", 0, 6, decimals=0),
    series(
        "Latência (p99 contínuo, p50 tracejado)",
        "Percentis calculados a partir do histograma nativo do k6.",
        [
            target(
                f"histogram_quantile(0.99, sum by (target) (rate(k6_http_req_duration_seconds{{{T}}}[$__rate_interval])))",
                "{{target}} p99",
                "A",
            ),
            target(
                f"histogram_quantile(0.50, sum by (target) (rate(k6_http_req_duration_seconds{{{T}}}[$__rate_interval])))",
                "{{target}} p50",
                "B",
            ),
        ],
        "s",
        12,
        6,
        extra_overrides=[dashed_p50],
    ),
    series(
        "Memória (RAM)",
        "Uso de RAM de cada container de API.",
        [target(f"bench_container_memory_bytes{{{APIS}}}")],
        "bytes",
        0,
        15,
    ),
    series(
        "CPU (núcleos)",
        "1.0 = um núcleo inteiro. O MySQL aparece em cinza: quando ele domina, a linguagem importa pouco.",
        [target('bench_container_cpu_cores{target=~"php-fpm|octane|laravel-rust|rust|mysql"}')],
        "short",
        12,
        15,
        decimals=1,
    ),
    series("Usuários virtuais (k6)", "Usuários simultâneos disparando requisições.", [target(vus)], "short", 0, 24, decimals=0),
    series("Erros (%)", "Fração de requisições com erro.", [target(errors)], "percentunit", 12, 24, decimals=1),
]

dashboard = {
    "uid": "php-vs-rust",
    "title": "PHP vs Rust — 1M de registros",
    "description": "Laravel (php-fpm), Laravel Octane (FrankenPHP), Laravel for Rust e Rust (Axum) contra o mesmo MySQL.",
    "tags": ["benchmark", "php", "rust", "laravel"],
    "timezone": "browser",
    "editable": True,
    "graphTooltip": 1,
    "refresh": "5s",
    "time": {"from": "now-15m", "to": "now"},
    "schemaVersion": 41,
    "templating": {
        "list": [
            {
                "name": "test",
                "label": "Cenário",
                "type": "query",
                "datasource": DS,
                "query": {"query": "label_values(k6_http_reqs_total, test)", "refId": "test"},
                "definition": "label_values(k6_http_reqs_total, test)",
                "refresh": 2,
                "multi": True,
                "includeAll": True,
                "allValue": ".*",
                "current": {"selected": True, "text": ["All"], "value": ["$__all"]},
                "sort": 1,
            }
        ]
    },
    "panels": panels,
}

out = Path(__file__).parent / "dashboards" / "php-vs-rust.json"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(dashboard, indent=2, ensure_ascii=False) + "\n")
print(f"ok: {out}")
