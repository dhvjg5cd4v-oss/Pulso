use std::{env, fs, path::PathBuf};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

const DIALOGS: &str = r#"
#include <windows.h>
#pragma code_page(65001)
2 DIALOGEX 0, 0, 295, 158
STYLE DS_SETFONT | DS_CENTER | DS_MODALFRAME | WS_POPUP | WS_CAPTION | WS_SYSMENU
CAPTION "Limites térmicos"
FONT 9, "Segoe UI"
BEGIN
    LTEXT "Informe o limite em °C da ficha técnica. Deixe em branco para usar o sensor.", -1, 11, 8, 272, 22
    LTEXT "", 220, 11, 32, 272, 10
    LTEXT "CPU", -1, 11, 48, 94, 11
    EDITTEXT 200, 110, 46, 46, 13, ES_NUMBER | ES_AUTOHSCROLL | WS_TABSTOP
    LTEXT "", 210, 166, 48, 117, 11
    LTEXT "", 221, 11, 68, 272, 10
    LTEXT "Núcleo da GPU", -1, 11, 84, 94, 11
    EDITTEXT 201, 110, 82, 46, 13, ES_NUMBER | ES_AUTOHSCROLL | WS_TABSTOP
    LTEXT "", 211, 166, 84, 117, 11
    LTEXT "Hotspot da GPU", -1, 11, 100, 94, 11
    EDITTEXT 202, 110, 98, 46, 13, ES_NUMBER | ES_AUTOHSCROLL | WS_TABSTOP
    LTEXT "", 212, 166, 100, 117, 11
    LTEXT "VRAM", -1, 11, 116, 94, 11
    EDITTEXT 203, 110, 114, 46, 13, ES_NUMBER | ES_AUTOHSCROLL | WS_TABSTOP
    LTEXT "", 213, 166, 116, 117, 11
    DEFPUSHBUTTON "Salvar", IDOK, 162, 136, 58, 14
    PUSHBUTTON "Cancelar", IDCANCEL, 225, 136, 58, 14
END

3 DIALOGEX 0, 0, 295, 150
STYLE DS_SETFONT | DS_CENTER | DS_MODALFRAME | WS_POPUP | WS_CAPTION | WS_SYSMENU
CAPTION "Aplicativos ignorados"
FONT 9, "Segoe UI"
BEGIN
    LTEXT "Digite um executável por linha. O Pulso pula esses aplicativos na captura manual e automática.", -1, 11, 8, 272, 25
    EDITTEXT 230, 11, 36, 272, 82, ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL | WS_TABSTOP
    DEFPUSHBUTTON "Salvar", IDOK, 162, 128, 58, 14
    PUSHBUTTON "Cancelar", IDCANCEL, 225, 128, 58, 14
END
"#;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let icon = out.join("pulso.ico");
    fs::write(&icon, icon_bytes()).expect("write Pulso icon");
    let manifest = out.join("pulso.manifest");
    fs::write(&manifest, MANIFEST).expect("write Pulso manifest");
    let resource = out.join("pulso.rc");
    let icon_path = icon.to_string_lossy().replace('\\', "/");
    let manifest_path = manifest.to_string_lossy().replace('\\', "/");
    fs::write(
        &resource,
        format!("1 ICON \"{icon_path}\"\n1 24 \"{manifest_path}\"\n{DIALOGS}"),
    )
    .expect("write Pulso resources");
    embed_resource::compile_for(&resource, ["pulso"], embed_resource::NONE)
        .manifest_required()
        .expect("embed Pulso resources");
}

fn icon_bytes() -> Vec<u8> {
    let sizes: [u8; 6] = [16, 24, 32, 48, 64, 128];
    let mut icon = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let dib = bitmap(size);
        icon.extend([size, size, 0, 0, 1, 0, 32, 0]);
        icon.extend((dib.len() as u32).to_le_bytes());
        let offset = 6 + sizes.len() * 16 + images.len();
        icon.extend((offset as u32).to_le_bytes());
        images.extend(dib);
    }
    icon.extend(images);
    icon
}

fn bitmap(size: u8) -> Vec<u8> {
    let side = u32::from(size);
    let mut dib = Vec::new();
    for field in [
        40,
        side,
        side * 2,
        32 << 16 | 1,
        0,
        side * side * 4,
        0,
        0,
        0,
        0,
    ] {
        dib.extend(field.to_le_bytes());
    }
    let stride = side.div_ceil(32) * 4;
    let mut mask = vec![0u8; (stride * side) as usize];
    for y in 0..side {
        for x in 0..side {
            let mut rgba = [0u32; 4];
            for dy in 0..4 {
                for dx in 0..4 {
                    let sample =
                        |pixel, step| (pixel as f64 + (step as f64 + 0.5) / 4.0) / side as f64;
                    let (px, py) = (sample(x, dx), 1.0 - sample(y, dy));
                    let edge_x = (px - 0.5).abs().max(0.30) - 0.30;
                    let edge_y = (py - 0.5).abs().max(0.30) - 0.30;
                    if edge_x.hypot(edge_y) <= 0.17 {
                        let color = if pulse(px, py) {
                            [124, 246, 205]
                        } else {
                            [17, 43, 41]
                        };
                        for (component, channel) in rgba.iter_mut().zip(color) {
                            *component += channel;
                        }
                        rgba[3] += 1;
                    }
                }
            }
            let alpha = rgba[3];
            if alpha == 0 {
                mask[(y * stride + x / 8) as usize] |= 1 << (7 - x % 8);
                dib.extend([0, 0, 0, 0]);
            } else {
                dib.extend([
                    (rgba[2] / alpha) as u8,
                    (rgba[1] / alpha) as u8,
                    (rgba[0] / alpha) as u8,
                    ((alpha * 255 + 8) / 16) as u8,
                ]);
            }
        }
    }
    dib.extend(mask);
    dib
}

fn pulse(x: f64, y: f64) -> bool {
    let points: [(f64, f64); 7] = [
        (0.16, 0.51),
        (0.33, 0.51),
        (0.42, 0.34),
        (0.53, 0.69),
        (0.65, 0.49),
        (0.73, 0.54),
        (0.84, 0.54),
    ];
    points.windows(2).any(|points| {
        let (ax, ay) = points[0];
        let (bx, by) = points[1];
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - ax - t * dx).hypot(y - ay - t * dy) < 0.046
    })
}
