//! Las llamadas directas a Windows. Es el único archivo donde se permite `unsafe`.
#![allow(unsafe_code, reason = "aquí se juntan todas las llamadas a Windows")]

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const LARGO_RUTA: u32 = 1024;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(acceso: u32, heredar: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(proceso: isize, opciones: u32, texto: *mut u16, largo: *mut u32) -> i32;
    fn CloseHandle(objeto: isize) -> i32;
    fn GetLocalTime(hora: *mut [u16; 8]);
}

/// Nombre del .exe de un proceso, por ejemplo `chrome.exe`.
pub(crate) fn nombre_proceso(pid: u32) -> Option<String> {
    let mut texto = [0u16; LARGO_RUTA as usize];
    let mut largo = LARGO_RUTA;
    // SAFETY: no recibe punteros; si falla devuelve 0.
    let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if proceso == 0 {
        return None;
    }
    // SAFETY: `largo` es el tamaño real de `texto`, y ambos viven durante la llamada.
    let ok = unsafe { QueryFullProcessImageNameW(proceso, 0, texto.as_mut_ptr(), &raw mut largo) } != 0;
    // SAFETY: `proceso` está abierto y no se vuelve a usar.
    unsafe { CloseHandle(proceso) };
    if !ok {
        return None;
    }
    let ruta = String::from_utf16_lossy(texto.get(..largo as usize)?);
    ruta.rsplit('\\').next().map(str::to_string)
}

/// Fecha y hora local, con forma de nombre de archivo: `2026-12-31_02-45-10`.
pub(crate) fn fecha_para_archivo() -> String {
    let mut h = [0u16; 8];
    // SAFETY: SYSTEMTIME son ocho u16: año, mes, día de la semana, día, hora, minuto, segundo, ms.
    unsafe { GetLocalTime(&raw mut h) };
    let [anio, mes, _, dia, hora, minuto, segundo, _] = h;
    format!("{anio:04}-{mes:02}-{dia:02}_{hora:02}-{minuto:02}-{segundo:02}")
}
