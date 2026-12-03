# Grava o dashboard do Grafana em modo kiosk até existir /out/.stop.
# Roda dentro da imagem do Playwright (ver scripts/record.sh).
import os
import sys
import time

from playwright.sync_api import sync_playwright

fmt, url = sys.argv[1], sys.argv[2]
# vertical: < 769px de largura faz o Grafana empilhar os painéis; o record.sh escala pra 1080x1920.
# (o vídeo do Playwright ignora device_scale_factor, por isso não dá pra gravar direto em 1080 empilhado)
w, h = (720, 1280) if fmt == "vertical" else (1920, 1080)

with sync_playwright() as p:
    # headless antigo (chromium-headless-shell) quebra os painéis do Grafana 13 com "Cannot access 'z' before initialization"
    browser = p.chromium.launch(channel="chromium")
    ctx = browser.new_context(
        viewport={"width": w, "height": h},
        color_scheme="dark",
        record_video_dir="/out/raw",
        record_video_size={"width": w, "height": h},
    )
    page = ctx.new_page()
    page.on("pageerror", lambda e: print("erro na página:", e, flush=True))
    page.goto(url, wait_until="networkidle")
    print("gravando", flush=True)
    while not os.path.exists("/out/.stop"):
        time.sleep(1)
    ctx.close()  # finaliza o .webm
    browser.close()
