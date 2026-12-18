"""Local web server for the tournament draw and scheduler."""
from __future__ import annotations

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, unquote, urlparse
import argparse
import json
import mimetypes
import socket
import sys
import threading
import time
import traceback
import webbrowser

from engine import EngineError, assign_referees, create_draw, schedule_with_referees, summarize, validate_export_ready
from exporter import export_workbook


BASE_DIR = Path(__file__).resolve().parent
WEB_DIR = BASE_DIR / "web"
MAX_BODY = 12 * 1024 * 1024
MIME_TYPES = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "application/javascript; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".ico": "image/x-icon",
}


def json_bytes(payload, status=200):
    return status, json.dumps(payload, ensure_ascii=False).encode("utf-8")


class TournamentHandler(BaseHTTPRequestHandler):
    server_version = "TournamentScheduler/1.0"

    def log_message(self, format, *args):
        sys.stdout.write("[%s] %s\n" % (self.log_date_time_string(), format % args))

    def _send(self, status: int, body: bytes, content_type: str, extra_headers=None):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        if extra_headers:
            for key, value in extra_headers.items():
                self.send_header(key, value)
        self.end_headers()
        self.wfile.write(body)

    def _send_json(self, payload, status=200):
        status, body = json_bytes(payload, status)
        self._send(status, body, "application/json; charset=utf-8")

    def _read_json(self):
        length = int(self.headers.get("Content-Length", "0"))
        if length <= 0:
            raise ValueError("请求内容为空")
        if length > MAX_BODY:
            raise ValueError("请求内容过大")
        raw = self.rfile.read(length)
        return json.loads(raw.decode("utf-8"))

    def do_GET(self):
        parsed = urlparse(self.path)
        if parsed.path == "/api/health":
            self._send_json({"ok": True, "service": "tournament-scheduler"})
            return
        if parsed.path in ("/", "/index.html"):
            self._serve_file(WEB_DIR / "index.html")
            return
        if parsed.path.startswith("/static/"):
            relative = unquote(parsed.path[len("/static/"):])
            candidate = (WEB_DIR / relative).resolve()
            try:
                candidate.relative_to(WEB_DIR.resolve())
            except ValueError:
                self._send_json({"ok": False, "error": "文件不存在"}, 404)
                return
            self._serve_file(candidate)
            return
        self._send_json({"ok": False, "error": "页面不存在"}, 404)

    def _serve_file(self, path: Path):
        if not path.exists() or not path.is_file():
            self._send_json({"ok": False, "error": "文件不存在"}, 404)
            return
        content_type = MIME_TYPES.get(path.suffix.lower()) or mimetypes.guess_type(str(path))[0] or "application/octet-stream"
        body = path.read_bytes()
        self._send(200, body, content_type)

    def do_POST(self):
        parsed = urlparse(self.path)
        try:
            payload = self._read_json()
            if parsed.path == "/api/draw":
                project = payload.get("project", payload)
                draw = create_draw(project, payload.get("randomSeed"))
                self._send_json({"ok": True, "draw": draw, "summary": summarize(project)})
                return
            if parsed.path == "/api/schedule":
                project = payload.get("project", {})
                draw = project.get("draw") or payload.get("draw")
                if not draw:
                    raise EngineError("请先完成抽签")
                allow_multiple = bool(payload.get("allowMultiplePerDay", False))
                desired = int(payload.get("desiredCandidates", 50))
                desired = max(1, min(50, desired))
                combined = schedule_with_referees(project, draw, allow_multiple, desired)
                self._send_json(
                    {
                        "ok": True,
                        "schedule": combined["schedule"],
                        "referees": combined["referees"],
                    }
                )
                return
            if parsed.path == "/api/referees":
                project = payload.get("project", {})
                schedule = project.get("schedule") or payload.get("schedule")
                if not schedule:
                    raise EngineError("请先生成赛程")
                referees = assign_referees(project, schedule)
                self._send_json({"ok": True, "referees": referees})
                return
            if parsed.path == "/api/export":
                project = payload.get("project", {})
                validate_export_ready(project)
                content = export_workbook(project)
                filename = f"{project.get('name', '赛事')}_赛事总表.xlsx"
                encoded = quote(filename)
                self._send(
                    200,
                    content,
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                    {
                        "Content-Disposition": f"attachment; filename*=UTF-8''{encoded}",
                    },
                )
                return
            self._send_json({"ok": False, "error": "接口不存在"}, 404)
        except EngineError as exc:
            self._send_json({"ok": False, "error": exc.message, "details": exc.details}, 400)
        except (ValueError, json.JSONDecodeError) as exc:
            self._send_json({"ok": False, "error": str(exc) or "请求格式不正确"}, 400)
        except Exception as exc:
            traceback.print_exc()
            self._send_json({"ok": False, "error": f"服务器处理失败：{exc}"}, 500)


def find_port(preferred: int) -> int:
    for port in range(preferred, preferred + 30):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                probe.bind(("127.0.0.1", port))
                return port
            except OSError:
                continue
    raise RuntimeError("找不到可用端口")


def main():
    parser = argparse.ArgumentParser(description="赛事抽签与赛程编排器")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--open", action="store_true", help="启动后自动打开浏览器")
    args = parser.parse_args()
    port = find_port(args.port)
    server = ThreadingHTTPServer(("127.0.0.1", port), TournamentHandler)
    url = f"http://127.0.0.1:{port}/"
    print("=" * 58)
    print("  赛事抽签与赛程编排器")
    print(f"  访问地址: {url}")
    print("  按 Ctrl+C 可停止服务")
    print("=" * 58)
    if args.open:
        threading.Thread(target=lambda: (time.sleep(0.65), webbrowser.open(url)), daemon=True).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n正在关闭服务...")
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
