"""
Exporter mínimo de CPU/RAM dos containers do benchmark para o Prometheus.

Lê a API do Docker (a mesma fonte do `docker stats`) pelo socket e expõe
/metrics. Usado no lugar do cAdvisor porque funciona igual no Linux e no
Docker Desktop (Mac/Windows), inclusive com o containerd image store.

Só biblioteca padrão do Python.
"""

import http.client
import json
import os
import socket
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

DOCKER_SOCK = os.environ.get("DOCKER_SOCK", "/var/run/docker.sock")
PORT = int(os.environ.get("PORT", "9100"))
# nome do container -> label "target" (o mesmo valor que o k6 usa)
TARGETS = {
    "bench-api-php-fpm": "php-fpm",
    "bench-api-octane": "octane",
    "bench-api-laravel-rust": "laravel-rust",
    "bench-api-rust": "rust",
    "bench-mysql": "mysql",
}

_lock = threading.Lock()
_samples: dict[str, dict] = {}


class UnixHTTPConnection(http.client.HTTPConnection):
    def __init__(self, path: str):
        super().__init__("localhost", timeout=30)
        self.unix_path = path

    def connect(self):
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.settimeout(30)
        sock.connect(self.unix_path)
        self.sock = sock


def compute(stats: dict) -> dict | None:
    """Converte um frame do /stats do Docker em núcleos de CPU e bytes de RAM (igual ao `docker stats`)."""
    cpu, pre = stats.get("cpu_stats") or {}, stats.get("precpu_stats") or {}
    try:
        cpu_delta = cpu["cpu_usage"]["total_usage"] - pre["cpu_usage"]["total_usage"]
        sys_delta = cpu["system_cpu_usage"] - pre["system_cpu_usage"]
    except (KeyError, TypeError):
        return None  # primeiro frame não tem "precpu"
    online = cpu.get("online_cpus") or len(cpu.get("cpu_usage", {}).get("percpu_usage") or []) or 1
    cores = (cpu_delta / sys_delta) * online if sys_delta > 0 and cpu_delta >= 0 else 0.0

    mem = stats.get("memory_stats") or {}
    usage = mem.get("usage", 0)
    extra = mem.get("stats") or {}
    cache = extra.get("inactive_file", extra.get("total_inactive_file", 0))  # cgroup v2 / v1
    return {"cpu_cores": cores, "memory_bytes": max(usage - cache, 0), "memory_limit_bytes": mem.get("limit", 0)}


def follow(container: str) -> None:
    """Acompanha o stream de stats de um container; reconecta se ele reiniciar."""
    target = TARGETS[container]
    while True:
        try:
            conn = UnixHTTPConnection(DOCKER_SOCK)
            conn.request("GET", f"/containers/{container}/stats?stream=true")
            resp = conn.getresponse()
            if resp.status != 200:
                raise RuntimeError(f"HTTP {resp.status}")
            while True:
                line = resp.readline()
                if not line:
                    raise RuntimeError("stream encerrado")
                line = line.strip()
                if not line:
                    continue
                data = json.loads(line)
                # container parado: o Docker manda frames zerados
                if not (data.get("cpu_stats") or {}).get("system_cpu_usage"):
                    with _lock:
                        _samples.pop(target, None)
                    continue
                sample = compute(data)
                if sample:
                    with _lock:
                        _samples[target] = {**sample, "ts": time.time()}
        except Exception:
            with _lock:
                _samples.pop(target, None)
            time.sleep(2)


def render() -> str:
    now = time.time()
    lines = [
        "# HELP bench_container_cpu_cores CPU em uso, em núcleos (1.0 = um núcleo inteiro).",
        "# TYPE bench_container_cpu_cores gauge",
        "# HELP bench_container_memory_bytes Memória em uso (sem page cache), como no docker stats.",
        "# TYPE bench_container_memory_bytes gauge",
        "# HELP bench_container_memory_limit_bytes Limite de memória do container.",
        "# TYPE bench_container_memory_limit_bytes gauge",
        "# HELP bench_container_up 1 se há métricas recentes do container.",
        "# TYPE bench_container_up gauge",
    ]
    with _lock:
        snapshot = dict(_samples)
    for target in TARGETS.values():
        s = snapshot.get(target)
        fresh = s is not None and now - s["ts"] < 10
        lines.append(f'bench_container_up{{target="{target}"}} {1 if fresh else 0}')
        if fresh:
            lines.append(f'bench_container_cpu_cores{{target="{target}"}} {s["cpu_cores"]:.4f}')
            lines.append(f'bench_container_memory_bytes{{target="{target}"}} {s["memory_bytes"]}')
            lines.append(f'bench_container_memory_limit_bytes{{target="{target}"}} {s["memory_limit_bytes"]}')
    return "\n".join(lines) + "\n"


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/metrics":
            self.send_response(404)
            self.end_headers()
            return
        body = render().encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; version=0.0.4")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    for name in TARGETS:
        threading.Thread(target=follow, args=(name,), daemon=True).start()
    print(f"exporter ouvindo em :{PORT}/metrics", flush=True)
    ThreadingHTTPServer(("0.0.0.0", PORT), Handler).serve_forever()
