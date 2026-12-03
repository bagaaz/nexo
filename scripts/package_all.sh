#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export RUSTUP_HOME="$ROOT/.toolchain/rustup"
export CARGO_HOME="$ROOT/.toolchain/cargo"
export PATH="$ROOT/.toolchain/bin:$CARGO_HOME/bin:$PATH"

VERSION="0.1.0"
DIST="$ROOT/dist"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

rm -rf "$DIST"
mkdir -p "$DIST"

(cd "$ROOT/assets" && "$ROOT/.toolchain/zig-linux-x86_64-0.13.0/zig" rc /fo "$ROOT/.toolchain/winlib/app.res" app.rc)

# Compila antes de empacotar: sem isto o script empacotava binários antigos de target/release.
echo "==> [0/4] Compilando release (Linux e Windows)..."
"$ROOT/.toolchain/run_cargo.sh" build --offline --release --bins
"$ROOT/.toolchain/run_cargo.sh" build --offline --release --target x86_64-pc-windows-gnu --bins

LINUX_APP="$ROOT/target/release/nexo"
LINUX_MCP="$ROOT/target/release/nexo-mcp"
WIN_APP="$ROOT/target/x86_64-pc-windows-gnu/release/nexo.exe"
WIN_MCP="$ROOT/target/x86_64-pc-windows-gnu/release/nexo-mcp.exe"

WIN_SETUP="$ROOT/target/x86_64-pc-windows-gnu/release/nexo-setup.exe"

for f in "$LINUX_APP" "$LINUX_MCP" "$WIN_APP" "$WIN_MCP" "$WIN_SETUP"; do
    if [ ! -f "$f" ]; then
        echo "Erro: binário ausente: $f" >&2
        exit 1
    fi
done

echo "==> [1/4] Gerando pacote Debian (.deb)..."
DEB_DIR="$STAGE/nexo_${VERSION}_amd64"
mkdir -p "$DEB_DIR/DEBIAN" \
         "$DEB_DIR/usr/bin" \
         "$DEB_DIR/usr/share/applications" \
         "$DEB_DIR/usr/share/icons/hicolor/scalable/apps"

cp "$LINUX_APP" "$DEB_DIR/usr/bin/nexo"
cp "$LINUX_MCP" "$DEB_DIR/usr/bin/nexo-mcp"
chmod 0755 "$DEB_DIR/usr/bin/nexo" "$DEB_DIR/usr/bin/nexo-mcp"
cp "$ROOT/assets/icon.svg" "$DEB_DIR/usr/share/icons/hicolor/scalable/apps/nexo.svg"

cat > "$DEB_DIR/usr/share/applications/nexo.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Nexo
Comment=Gestão de Projetos, Tarefas, Wiki, API REST e Servidor MCP Local
Exec=nexo
Icon=nexo
Terminal=false
Categories=Development;ProjectManagement;Office;
Keywords=plane;kanban;projects;issues;mcp;
StartupWMClass=nexo
EOF

INSTALLED_KB=$(du -sk "$DEB_DIR/usr" | awk '{print $1}')
cat > "$DEB_DIR/DEBIAN/control" <<EOF
Package: nexo
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.35), libfontconfig1, libfreetype6, libxkbcommon0
Maintainer: Nexo <local@localhost>
Description: Nexo — Gestão de projetos single-user ultraleve em Rust + Slint
 Versão nativa, rápida e local inspirada no Plane com Lista, Kanban, Side Peek,
 Páginas (Wiki), Command Palette (Ctrl+K), API REST (/api/v1/) e Servidor MCP.
EOF

find "$DEB_DIR" -type d -exec chmod 0755 {} +
chmod 0644 "$DEB_DIR/DEBIAN/control" "$DEB_DIR/usr/share/applications/nexo.desktop" "$DEB_DIR/usr/share/icons/hicolor/scalable/apps/nexo.svg"
dpkg-deb --root-owner-group --build "$DEB_DIR" "$DIST/nexo_${VERSION}_amd64.deb" >/dev/null

echo "==> [2/4] Gerando pacote universal Linux (.tar.gz com install.sh)..."
TGZ_DIR="$STAGE/nexo-linux-x86_64"
mkdir -p "$TGZ_DIR"
cp "$LINUX_APP" "$TGZ_DIR/nexo"
cp "$LINUX_MCP" "$TGZ_DIR/nexo-mcp"
cp "$ROOT/assets/icon.svg" "$TGZ_DIR/nexo.svg"
chmod 0755 "$TGZ_DIR/nexo" "$TGZ_DIR/nexo-mcp"

cat > "$TGZ_DIR/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mkdir -p "$HOME/.local/bin" \
         "$HOME/.local/share/applications" \
         "$HOME/.local/share/icons/hicolor/scalable/apps"
install -m 0755 "$HERE/nexo" "$HOME/.local/bin/nexo"
install -m 0755 "$HERE/nexo-mcp" "$HOME/.local/bin/nexo-mcp"
install -m 0644 "$HERE/nexo.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/nexo.svg"
cat > "$HOME/.local/share/applications/nexo.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Nexo
Comment=Gestão de Projetos, Tarefas, Wiki, API REST e Servidor MCP Local
Exec=$HOME/.local/bin/nexo
Icon=$HOME/.local/share/icons/hicolor/scalable/apps/nexo.svg
Terminal=false
Categories=Development;ProjectManagement;Office;
DESKTOP
echo "Nexo instalado em ~/.local/bin/{nexo,nexo-mcp}!"
EOF

cat > "$TGZ_DIR/uninstall.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
rm -f "$HOME/.local/bin/nexo" \
      "$HOME/.local/bin/nexo-mcp" \
      "$HOME/.local/share/applications/nexo.desktop" \
      "$HOME/.local/share/icons/hicolor/scalable/apps/nexo.svg"
echo "Nexo desinstalado (banco preservado em ~/.local/share/nexo)."
EOF
chmod 0755 "$TGZ_DIR/install.sh" "$TGZ_DIR/uninstall.sh"

tar -C "$STAGE" -czf "$DIST/nexo-linux-x86_64.tar.gz" "nexo-linux-x86_64"

echo "==> [3/4] Montando instalador nativo Win32 (.exe single-file com RT_MANIFEST asInvoker)..."
python3 - "$WIN_SETUP" "$WIN_APP" "$WIN_MCP" "$DIST/Nexo-Setup-${VERSION}-x64.exe" <<'PY'
import struct, sys, zlib
stub = open(sys.argv[1], "rb").read()
app_z = zlib.compress(open(sys.argv[2], "rb").read(), 9)
mcp_z = zlib.compress(open(sys.argv[3], "rb").read(), 9)
trailer = struct.pack("<QQ8s", len(app_z), len(mcp_z), b"PLNLCL01")
with open(sys.argv[4], "wb") as out:
    out.write(stub)
    out.write(app_z)
    out.write(mcp_z)
    out.write(trailer)
PY

echo "==> [4/4] Gerando pacote portátil Windows (.zip)..."
WIN_DIR="$STAGE/Nexo-Windows-x64"
mkdir -p "$WIN_DIR"
cp "$WIN_APP" "$WIN_DIR/nexo.exe"
cp "$WIN_MCP" "$WIN_DIR/nexo-mcp.exe"
cp "$ROOT/assets/app.ico" "$WIN_DIR/app.ico"
cp "$ROOT/assets/icon.svg" "$WIN_DIR/icon.svg"
cat > "$WIN_DIR/LEIAME.txt" <<'EOF'
Nexo v0.1.0 (Edição Portátil Windows x64)
================================================
- Execute nexo.exe diretamente (não exige instalação nem privilégios de Administrador).
- Inicia automaticamente a API REST (/api/v1/) e MCP HTTP (/mcp) em http://127.0.0.1:43110.
- Use nexo-mcp.exe como servidor MCP stdio no Claude Desktop, Cursor, VS Code ou Antigravity.
- Banco SQLite salvo em %LOCALAPPDATA%\Nexo\nexo.db (ou defina NEXO_DB_PATH para pendrive).
EOF

(cd "$STAGE" && zip -qr "$DIST/nexo-windows-x86_64-portable.zip" "Nexo-Windows-x64")

rm -f "$DIST"/*.lib "$DIST"/*.pdb
(cd "$DIST" && sha256sum * > SHA256SUMS.txt)
echo "==> Artefatos prontos em $DIST:"
ls -lh "$DIST"
