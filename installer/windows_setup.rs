#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use flate2::read::ZlibDecoder;
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(target_os = "windows")]
use std::ptr::{null, null_mut};

const ICON_ICO: &[u8] = include_bytes!("../assets/app.ico");
const TRAILER_MAGIC: &[u8; 8] = b"PLNLCL01";
const VERSION: &str = "0.1.0";

fn extract_embedded_payload() -> Result<(Vec<u8>, Vec<u8>, Vec<u8>), String> {
    let self_path = env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut f = fs::File::open(&self_path).map_err(|e| format!("open self: {e}"))?;
    let total_len = f.metadata().map_err(|e| e.to_string())?.len();
    if total_len < 24 {
        return Err("Executável de instalação incompleto.".into());
    }
    f.seek(SeekFrom::End(-24)).map_err(|e| e.to_string())?;
    let mut tr = [0u8; 24];
    f.read_exact(&mut tr).map_err(|e| e.to_string())?;
    if &tr[16..24] != TRAILER_MAGIC {
        return Err("Pacote de instalação ausente (rode o instalador oficial Nexo-Setup).".into());
    }
    let app_zlen = u64::from_le_bytes(tr[0..8].try_into().unwrap());
    let mcp_zlen = u64::from_le_bytes(tr[8..16].try_into().unwrap());
    let stub_len = total_len
        .checked_sub(24 + app_zlen + mcp_zlen)
        .ok_or_else(|| "Tamanho de pacote inválido.".to_string())?;

    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut stub_exe = vec![0u8; stub_len as usize];
    f.read_exact(&mut stub_exe).map_err(|e| e.to_string())?;

    let mut app_z = vec![0u8; app_zlen as usize];
    f.read_exact(&mut app_z).map_err(|e| e.to_string())?;
    let mut mcp_z = vec![0u8; mcp_zlen as usize];
    f.read_exact(&mut mcp_z).map_err(|e| e.to_string())?;

    let mut app_raw = Vec::new();
    ZlibDecoder::new(app_z.as_slice())
        .read_to_end(&mut app_raw)
        .map_err(|e| format!("Falha ao descompactar nexo.exe: {e}"))?;
    let mut mcp_raw = Vec::new();
    ZlibDecoder::new(mcp_z.as_slice())
        .read_to_end(&mut mcp_raw)
        .map_err(|e| format!("Falha ao descompactar nexo-mcp.exe: {e}"))?;

    Ok((stub_exe, app_raw, mcp_raw))
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: usize, text: *const u16, caption: *const u16, utype: u32) -> i32;
    fn SendMessageTimeoutW(
        hwnd: usize,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

#[cfg(target_os = "windows")]
#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        hkey: usize,
        subkey: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        sec: *const u8,
        phk: *mut usize,
        disp: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hkey: usize,
        name: *const u16,
        reserved: u32,
        dtype: u32,
        data: *const u8,
        cbdata: u32,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: usize,
        name: *const u16,
        reserved: *mut u32,
        dtype: *mut u32,
        data: *mut u8,
        cbdata: *mut u32,
    ) -> i32;
    fn RegDeleteTreeW(hkey: usize, subkey: *const u16) -> i32;
    fn RegCloseKey(hkey: usize) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut u8, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        unk_outer: *mut u8,
        ctx: u32,
        riid: *const Guid,
        ppv: *mut *mut *mut usize,
    ) -> i32;
}

#[cfg(target_os = "windows")]
fn wstr(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn msg_box(title: &str, text: &str, flags: u32) -> i32 {
    let t = wstr(title);
    let b = wstr(text);
    unsafe { MessageBoxW(0, b.as_ptr(), t.as_ptr(), flags) }
}

#[cfg(not(target_os = "windows"))]
fn msg_box(_title: &str, _text: &str, _flags: u32) -> i32 {
    6
}

#[cfg(target_os = "windows")]
fn create_shortcut(lnk_path: &Path, target_exe: &Path, work_dir: &Path, desc: &str) {
    const CLSID_SHELL_LINK: Guid = Guid {
        d1: 0x00021401,
        d2: 0x0000,
        d3: 0x0000,
        d4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: Guid = Guid {
        d1: 0x000214F9,
        d2: 0x0000,
        d3: 0x0000,
        d4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: Guid = Guid {
        d1: 0x0000010B,
        d2: 0x0000,
        d3: 0x0000,
        d4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    unsafe {
        let _ = CoInitializeEx(null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let mut sl: *mut *mut usize = null_mut();
        if CoCreateInstance(
            &CLSID_SHELL_LINK,
            null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ISHELL_LINK_W,
            &mut sl,
        ) >= 0
            && !sl.is_null()
        {
            let vtbl = *sl;
            type QueryInterfaceFn =
                unsafe extern "system" fn(*mut *mut usize, *const Guid, *mut *mut *mut usize) -> i32;
            type ReleaseFn = unsafe extern "system" fn(*mut *mut usize) -> u32;
            type SetStrFn = unsafe extern "system" fn(*mut *mut usize, *const u16) -> i32;
            type SetIconFn = unsafe extern "system" fn(*mut *mut usize, *const u16, i32) -> i32;
            type SaveFn = unsafe extern "system" fn(*mut *mut usize, *const u16, i32) -> i32;

            let set_desc: SetStrFn = std::mem::transmute(*vtbl.add(7));
            let set_dir: SetStrFn = std::mem::transmute(*vtbl.add(9));
            let set_icon: SetIconFn = std::mem::transmute(*vtbl.add(17));
            let set_path: SetStrFn = std::mem::transmute(*vtbl.add(20));
            let query_interface: QueryInterfaceFn = std::mem::transmute(*vtbl.add(0));
            let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

            let p_exe = wstr(&target_exe.display().to_string());
            let p_dir = wstr(&work_dir.display().to_string());
            let p_dsc = wstr(desc);

            let _ = set_path(sl, p_exe.as_ptr());
            let _ = set_dir(sl, p_dir.as_ptr());
            let _ = set_desc(sl, p_dsc.as_ptr());
            let _ = set_icon(sl, p_exe.as_ptr(), 0);

            let mut pf: *mut *mut usize = null_mut();
            if query_interface(sl, &IID_IPERSIST_FILE, &mut pf) >= 0 && !pf.is_null() {
                let pf_vtbl = *pf;
                let save: SaveFn = std::mem::transmute(*pf_vtbl.add(6));
                let pf_release: ReleaseFn = std::mem::transmute(*pf_vtbl.add(2));
                let p_lnk = wstr(&lnk_path.display().to_string());
                let _ = save(pf, p_lnk.as_ptr(), 1);
                let _ = pf_release(pf);
            }
            let _ = release(sl);
        }
        CoUninitialize();
    }
}

#[cfg(not(target_os = "windows"))]
fn create_shortcut(_lnk_path: &Path, _target_exe: &Path, _work_dir: &Path, _desc: &str) {}

#[cfg(target_os = "windows")]
fn configure_registry_and_path(dir: &str, exe_path: &str, uninst_cmd: &str) {
    const HKCU: usize = 0x80000001;
    const KEY_RW: u32 = 0x2001F;
    unsafe {
        // 1. Adicionar diretório ao PATH do usuário (HKCU\Environment)
        let mut hk_env: usize = 0;
        let env_sub = wstr("Environment");
        if RegCreateKeyExW(HKCU, env_sub.as_ptr(), 0, null(), 0, KEY_RW, null(), &mut hk_env, null_mut()) == 0 {
            let path_name = wstr("Path");
            let mut dtype: u32 = 0;
            let mut cb: u32 = 0;
            let mut existing = String::new();
            if RegQueryValueExW(hk_env, path_name.as_ptr(), null_mut(), &mut dtype, null_mut(), &mut cb) == 0 && cb >= 2 {
                let mut buf = vec![0u16; (cb as usize / 2) + 1];
                if RegQueryValueExW(
                    hk_env,
                    path_name.as_ptr(),
                    null_mut(),
                    &mut dtype,
                    buf.as_mut_ptr() as *mut u8,
                    &mut cb,
                ) == 0
                {
                    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    existing = String::from_utf16_lossy(&buf[..len]);
                }
            }
            let already = existing
                .split(';')
                .any(|p| p.trim().eq_ignore_ascii_case(dir));
            if !already {
                let new_val = if existing.trim().is_empty() {
                    dir.to_string()
                } else if existing.ends_with(';') {
                    format!("{existing}{dir}")
                } else {
                    format!("{existing};{dir}")
                };
                let wval = wstr(&new_val);
                let reg_type = if dtype == 2 { 2 } else { 1 };
                let _ = RegSetValueExW(
                    hk_env,
                    path_name.as_ptr(),
                    0,
                    reg_type,
                    wval.as_ptr() as *const u8,
                    (wval.len() * 2) as u32,
                );
            }
            let _ = RegCloseKey(hk_env);
        }

        // 2. Registrar em Aplicativos Instalados do Usuário (HKCU, sem exigir Administrador)
        let mut hk_un: usize = 0;
        let un_sub = wstr(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Nexo");
        if RegCreateKeyExW(HKCU, un_sub.as_ptr(), 0, null(), 0, KEY_RW, null(), &mut hk_un, null_mut()) == 0 {
            for (k, v) in [
                ("DisplayName", "Nexo"),
                ("DisplayVersion", VERSION),
                ("Publisher", "DevConecta"),
                ("DisplayIcon", exe_path),
                ("InstallLocation", dir),
                ("UninstallString", uninst_cmd),
            ] {
                let wk = wstr(k);
                let wv = wstr(v);
                let _ = RegSetValueExW(
                    hk_un,
                    wk.as_ptr(),
                    0,
                    1, // REG_SZ
                    wv.as_ptr() as *const u8,
                    (wv.len() * 2) as u32,
                );
            }
            for k in ["NoModify", "NoRepair"] {
                let wk = wstr(k);
                let one: u32 = 1;
                let _ = RegSetValueExW(hk_un, wk.as_ptr(), 0, 4, &one as *const u32 as *const u8, 4);
            }
            let _ = RegCloseKey(hk_un);
        }

        // Notificar Windows Explorer da atualização de variáveis de ambiente
        let mut res: usize = 0;
        let _ = SendMessageTimeoutW(0xFFFF, 0x001A, 0, env_sub.as_ptr() as isize, 0x0002, 1000, &mut res);
    }
}

#[cfg(not(target_os = "windows"))]
fn configure_registry_and_path(_dir: &str, _exe_path: &str, _uninst_cmd: &str) {}

fn install_dir() -> PathBuf {
    let base = env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Nexo"));
    base.join("Programs").join("Nexo")
}

fn shortcut_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(appdata) = env::var("APPDATA") {
        out.push(
            PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs\Nexo.lnk"),
        );
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        out.push(PathBuf::from(profile).join(r"Desktop\Nexo.lnk"));
    }
    out
}

fn run_uninstall(silent: bool) {
    let target_dir = install_dir();
    for lnk in shortcut_paths() {
        let _ = fs::remove_file(lnk);
    }
    #[cfg(target_os = "windows")]
    unsafe {
        let sub = wstr(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Nexo");
        let _ = RegDeleteTreeW(0x80000001, sub.as_ptr());
    }
    let _ = fs::remove_file(target_dir.join("nexo.exe"));
    let _ = fs::remove_file(target_dir.join("nexo-mcp.exe"));
    let _ = fs::remove_file(target_dir.join("app.ico"));
    if !silent {
        msg_box(
            "Nexo — Desinstalado",
            "Nexo foi removido (seus dados em %LOCALAPPDATA%\\Nexo foram preservados).",
            0x40,
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/S") || a == "--silent");
    if args.iter().any(|a| a == "--uninstall") {
        run_uninstall(silent);
        return;
    }

    let target_dir = install_dir();
    let dir_display = target_dir.display().to_string();

    if !silent {
        let ans = msg_box(
            "Instalador — Nexo v0.1.0",
            &format!(
                "Deseja instalar o Nexo v{VERSION} (Interface Nativa + API REST + Servidor MCP)?\n\nPasta de destino:\n{dir_display}\n\n• Cria atalhos no Menu Iniciar e na Área de Trabalho\n• Adiciona nexo-mcp.exe ao PATH do usuário (sem exigir Administrador)"
            ),
            0x24,
        );
        if ans != 6 {
            return;
        }
    }

    if let Err(e) = fs::create_dir_all(&target_dir) {
        if !silent {
            msg_box(
                "Erro na Instalação",
                &format!("Não foi possível criar a pasta {dir_display}:\n{e}"),
                0x10,
            );
        }
        std::process::exit(1);
    }

    let (stub_exe, app_bytes, mcp_bytes) = match extract_embedded_payload() {
        Ok(v) => v,
        Err(e) => {
            if !silent {
                msg_box("Erro no Instalador", &e, 0x10);
            }
            std::process::exit(1);
        }
    };

    let app_path = target_dir.join("nexo.exe");
    let mcp_path = target_dir.join("nexo-mcp.exe");
    let ico_path = target_dir.join("app.ico");
    let uninst_exe = target_dir.join("Nexo-Uninstall.exe");

    for (path, bytes) in [
        (&app_path, app_bytes.as_slice()),
        (&mcp_path, mcp_bytes.as_slice()),
        (&ico_path, ICON_ICO),
        (&uninst_exe, stub_exe.as_slice()),
    ] {
        if let Err(e) = fs::write(path, bytes) {
            if !silent {
                msg_box(
                    "Erro ao gravar arquivos",
                    &format!(
                        "Falha ao gravar {}:\n{e}\n\nFeche o Nexo caso esteja aberto e tente novamente.",
                        path.display()
                    ),
                    0x10,
                );
            }
            std::process::exit(1);
        }
    }

    for lnk in shortcut_paths() {
        if let Some(parent) = lnk.parent() {
            let _ = fs::create_dir_all(parent);
        }
        create_shortcut(
            &lnk,
            &app_path,
            &target_dir,
            "Nexo - Gestao de Projetos Nativa",
        );
    }

    let uninst_cmd = format!("\"{}\" --uninstall", uninst_exe.display());
    configure_registry_and_path(&dir_display, &app_path.display().to_string(), &uninst_cmd);

    if !silent {
        let launch = msg_box(
            "Instalação Concluída — Nexo",
            &format!(
                "Nexo v{VERSION} instalado com sucesso em:\n{dir_display}\n\nDica: ao fechar a janela, o Nexo continua na bandeja do sistema (perto do relógio). Para encerrar de vez, clique com o botão direito no ícone e escolha Sair.\n\nDeseja iniciar o Nexo agora?"
            ),
            0x44,
        );
        if launch == 6 {
            let _ = Command::new(&app_path).current_dir(&target_dir).spawn();
        }
    }
}
