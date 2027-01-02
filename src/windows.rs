//! Las llamadas directas a Windows. Es el único archivo donde se permite `unsafe`.
#![allow(unsafe_code, reason = "aquí se juntan todas las llamadas a Windows")]

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const LARGO_RUTA: u32 = 1024;
const GMEM_MOVEABLE: u32 = 2;
const CF_UNICODETEXT: u32 = 13;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(acceso: u32, heredar: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(proceso: isize, opciones: u32, texto: *mut u16, largo: *mut u32) -> i32;
    fn CloseHandle(objeto: isize) -> i32;
    fn GetLocalTime(hora: *mut [u16; 8]);
    fn GlobalAlloc(opciones: u32, bytes: usize) -> isize;
    fn GlobalLock(memoria: isize) -> *mut u16;
    fn GlobalUnlock(memoria: isize) -> i32;
    fn GlobalFree(memoria: isize) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetActiveWindow() -> isize;
    fn OpenClipboard(ventana: isize) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(formato: u32, memoria: isize) -> isize;
    fn CloseClipboard() -> i32;
}

/// Pone el texto en el portapapeles de Windows. Devuelve si lo logró.
#[must_use]
pub fn copiar(texto: &str) -> bool {
    // Otro programa puede tenerlo ocupado un instante.
    let abierto = (0..10).any(|intento| {
        std::thread::sleep(std::time::Duration::from_millis(if intento == 0 { 0 } else { 10 }));
        // SAFETY: no recibe punteros; la ventana activa es la de Donna, o 0 si no hay.
        unsafe { OpenClipboard(GetActiveWindow()) != 0 }
    });
    if !abierto {
        return false;
    }
    // SAFETY: el portapapeles está abierto, y se cierra aquí mismo.
    let vacio = unsafe { EmptyClipboard() } != 0;
    let copiado = vacio && entregar(texto);
    // SAFETY: lo abrió esta función.
    unsafe { CloseClipboard() };
    copiado
}

/// Le entrega el texto al portapapeles, que ya debe estar abierto y vacío.
fn entregar(texto: &str) -> bool {
    let letras: Vec<u16> = texto.encode_utf16().chain([0]).collect();
    // SAFETY: no recibe punteros; si falla devuelve 0.
    let memoria = unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of_val(letras.as_slice())) };
    if memoria == 0 {
        return false;
    }
    // SAFETY: `memoria` se acaba de apartar; si falla devuelve nulo.
    let destino = unsafe { GlobalLock(memoria) };
    let entregado = !destino.is_null() && {
        // SAFETY: `destino` tiene el tamaño de `letras` y nadie más lo usa.
        unsafe { destino.copy_from_nonoverlapping(letras.as_ptr(), letras.len()) };
        // SAFETY: está bloqueada por la llamada de arriba.
        unsafe { GlobalUnlock(memoria) };
        // SAFETY: el portapapeles está abierto; si la acepta, la memoria pasa a ser de Windows.
        unsafe { SetClipboardData(CF_UNICODETEXT, memoria) != 0 }
    };
    if !entregado {
        // SAFETY: Windows no la aceptó, así que sigue siendo nuestra.
        unsafe { GlobalFree(memoria) };
    }
    entregado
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
