#!/usr/bin/env python3
"""Teste E2E completo: MCP stdio + Servidor HTTP (/health, /api/v1/*, /mcp) + UI Slint."""

import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN_APP = os.path.join(ROOT, "target", "release", "nexo")
BIN_MCP = os.path.join(ROOT, "target", "release", "nexo-mcp")


def test_mcp_stdio(db_path: str):
    env = os.environ.copy()
    env["NEXO_DB_PATH"] = db_path
    reqs = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {"name": "project", "arguments": {"action": "list"}},
        },
        {
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "workitem",
                "arguments": {
                    "action": "list",
                    "pql": "stateGroup IN openStates()",
                },
            },
        },
        {
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {"name": "list_projects", "arguments": {}},
        },
    ]
    payload = "\n".join(json.dumps(r) for r in reqs) + "\n"
    proc = subprocess.run(
        [BIN_MCP],
        input=payload,
        text=True,
        capture_output=True,
        env=env,
        timeout=10,
    )
    assert proc.returncode == 0, f"nexo-mcp falhou: {proc.stderr}"
    lines = [json.loads(line) for line in proc.stdout.strip().splitlines() if line.strip()]
    assert len(lines) == 5, f"Esperava 5 respostas JSON-RPC, recebeu {len(lines)}"
    assert lines[0]["result"]["serverInfo"]["name"] == "nexo-mcp"
    assert len(lines[1]["result"]["tools"]) == 11
    projects = json.loads(lines[2]["result"]["content"][0]["text"])["results"]
    assert len(projects) >= 1 and projects[0]["identifier"] == "APP"
    open_items = json.loads(lines[3]["result"]["content"][0]["text"])["results"]
    assert len(open_items) >= 3
    legacy_projects = json.loads(lines[4]["result"]["content"][0]["text"])["results"]
    assert len(legacy_projects) == len(projects)
    print(f"[OK] MCP stdio: {len(lines[1]['result']['tools'])} tools canônicos + aliases legados + {len(open_items)} itens via PQL")
    return projects[0]["id"]


def http_json(method: str, url: str, api_key: str = None, body: dict = None):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["X-API-Key"] = api_key
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=5) as resp:
        raw = resp.read().decode("utf-8")
        return resp.status, (json.loads(raw) if raw else None)


def test_http_api_and_mcp(db_path: str, project_id: str):
    port = 43197
    env = os.environ.copy()
    env["NEXO_DB_PATH"] = db_path
    env["NEXO_PORT"] = str(port)
    srv = subprocess.Popen(
        [BIN_APP, "--headless"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        base = f"http://127.0.0.1:{port}"
        for _ in range(30):
            try:
                st, health = http_json("GET", f"{base}/health")
                if st == 200:
                    break
            except Exception:
                time.sleep(0.1)
        else:
            raise RuntimeError("Servidor HTTP não respondeu a tempo")

        assert health["status"] == "ok"

        # Ler API key do SQLite via python sqlite3
        import sqlite3
        conn = sqlite3.connect(db_path)
        api_key = conn.execute("SELECT val FROM app_kv WHERE key = 'api_key'").fetchone()[0]
        conn.close()

        # 1. GET /api/v1/users/me/
        st, me = http_json("GET", f"{base}/api/v1/users/me/", api_key)
        assert st == 200 and me["display_name"]

        # 2. POST /api/v1/workspaces/local/projects/{pid}/work-items/
        st, created = http_json(
            "POST",
            f"{base}/api/v1/workspaces/local/projects/{project_id}/work-items/",
            api_key,
            {"name": "Tarefa criada via REST E2E", "priority": "urgent"},
        )
        assert st == 201 and created["key"] == "APP-5", f"Resposta inesperada: {st} {created}"

        # 3. GET por identificador legível /api/v1/workspaces/local/work-items/APP-5/
        st, fetched = http_json("GET", f"{base}/api/v1/workspaces/local/work-items/APP-5/", api_key)
        assert st == 200 and fetched["name"] == "Tarefa criada via REST E2E"

        # 4. Envelope paginado Plane em /work-items/
        st, env_list = http_json(
            "GET",
            f"{base}/api/v1/workspaces/local/projects/{project_id}/work-items/",
            api_key,
        )
        assert st == 200 and "results" in env_list and env_list["total_count"] == 5

        # 5. Busca FTS5 via /api/v1/workspaces/local/work-items/search/?search=REST
        st, srch = http_json(
            "GET",
            f"{base}/api/v1/workspaces/local/work-items/search/?search=REST",
            api_key,
        )
        assert st == 200 and len(srch["issues"]) == 1

        # 6. Streamable HTTP MCP em POST /mcp
        st, mcp_res = http_json(
            "POST",
            f"{base}/mcp",
            api_key,
            {
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {"name": "get_pql_reference", "arguments": {}},
            },
        )
        assert st == 200 and "openStates()" in mcp_res["result"]["content"][0]["text"]
        print("[OK] HTTP REST /api/v1/* + Streamable HTTP /mcp validados com sucesso")
    finally:
        srv.terminate()
        srv.wait(timeout=5)


def test_gui_smoke(db_path: str):
    env = os.environ.copy()
    env["NEXO_DB_PATH"] = db_path
    env["NEXO_PORT"] = "43198"
    env["SLINT_BACKEND"] = "winit-software"
    proc = subprocess.run(
        [BIN_APP, "--smoke-ui"],
        env=env,
        capture_output=True,
        text=True,
        timeout=10,
    )
    assert proc.returncode == 0, f"Smoke UI falhou ({proc.returncode}): {proc.stderr}"
    print("[OK] Interface nativa Slint inicializada, renderizada e encerrada sem erros")


def has_live_display() -> bool:
    wd = os.environ.get("WAYLAND_DISPLAY")
    xdg = os.environ.get("XDG_RUNTIME_DIR", "")
    if wd and os.path.exists(os.path.join(xdg, wd)):
        return True
    disp = os.environ.get("DISPLAY", "")
    if disp.startswith(":"):
        num = disp[1:].split(".")[0]
        if os.path.exists(f"/tmp/.X11-unix/X{num}"):
            return True
    return False


def main():
    with tempfile.TemporaryDirectory() as tmp:
        db_path = os.path.join(tmp, "e2e_plane.db")
        pid = test_mcp_stdio(db_path)
        test_http_api_and_mcp(db_path, pid)
        if has_live_display():
            test_gui_smoke(db_path)
        else:
            print("[SKIP] Socket Wayland/X11 não montado neste ambiente isolado (--smoke-ui)")


if __name__ == "__main__":
    main()
