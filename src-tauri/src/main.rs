// Sem janela de console: o app vive na bandeja e na pílula flutuante.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    escriba_lib::run()
}
