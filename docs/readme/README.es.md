# nmerge

[English](../../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · **Español**

Una herramienta para comparar archivos y carpetas en Windows, macOS y Linux, inspirada en WinMerge.
La interfaz está hecha con [NSH](https://github.com/longbridge/nsh) y el motor de comparación es una biblioteca de Rust independiente.

> Cada envío se compila, se prueba y se inicia en Windows y macOS en GitHub. El programa es joven y aún se ha usado poco a diario: guarda copias de los archivos importantes.

## Qué hace

- **Texto**: dos o tres paneles, diferencias por línea y dentro de la línea, edición, copia de diferencias, deshacer, buscar y reemplazar, marcadores, líneas movidas, colores de sintaxis, parches e informes HTML.
- **Combinación de tres**: automática, con archivos en conflicto y un panel de resultado donde se elige un lado para cada conflicto.
- **Carpetas**: dos o tres carpetas, 7 métodos de comparación, filtros, 30 columnas, copiar, mover, eliminar y renombrar, archivos renombrados y archivos comprimidos (zip, tar, 7z) abiertos como carpetas.
- **Tablas**: archivos CSV y TSV en columnas, con columnas que se pueden ignorar.
- **Imágenes**: zonas marcadas, superposición, barrido, zoom, giro, animaciones, SVG y texto reconocido en las imágenes.
- **Binario**: vista hexadecimal y de caracteres, edición, plantillas, codificar y decodificar.
- **Páginas web**: páginas lado a lado y sincronizadas, comparadas por texto, captura, código o archivos usados.
- **Complementos**: desempaquetado, preproceso, alineación y scripts de edición, también con tus propios comandos.

## Instalación

Con [Homebrew](https://brew.sh) en macOS o Linux:

```sh
brew tap gokouten/nmerge https://github.com/gokouten/nmerge
brew install --cask gokouten/nmerge/nmerge
```

Con [Chocolatey](https://chocolatey.org) en Windows, en una terminal de administrador:

```powershell
choco source add -n=nmerge -s="https://raw.githubusercontent.com/gokouten/nmerge/main/choco/feed/index.json"
choco install nmerge
```

En Ubuntu 24.04, Debian 13 o posterior, con el paquete .deb:

```sh
curl -LO https://github.com/gokouten/nmerge/releases/latest/download/nmerge-Linux-amd64.deb
sudo apt install ./nmerge-Linux-amd64.deb
```

Así también tendrás el comando `nmerge` en la terminal. O descarga un paquete desde [Releases](https://github.com/gokouten/nmerge/releases):

- **Windows**: descomprime y ejecuta `nmerge.exe`. No hay que instalar nada más.
- **macOS**: descomprime y arrastra `nmerge.app` a Aplicaciones. Funciona en Apple silicon e Intel. La aplicación no está firmada con un certificado de desarrollador y macOS la bloquea la primera vez: haz doble clic, abre Ajustes del Sistema > Privacidad y seguridad, baja y elige «Abrir igualmente».
- **Linux**: necesita GTK 4 y, para las páginas web, WebKitGTK 6.0.

### Compilar desde el código

Necesitas Rust y, en Linux, los paquetes de desarrollo de GTK 4 (Ubuntu: `libgtk-4-dev clang`).

```sh
cargo run --release -- left.txt right.txt
cargo run --release -- left.txt middle.txt right.txt
cargo run --release -- left-folder right-folder
cargo test --workspace
```

## Idioma

La interfaz sigue el idioma del sistema. Puedes elegir otro en Opciones > General.
(Desde la versión 0.16; las anteriores solo están en chino.)

## Atajos en macOS

Usan Ctrl, como en Windows; deshacer, cortar, copiar, pegar y seleccionar todo también funcionan con ⌘.
En Opciones > Atajos puedes cambiar Ctrl por ⌘, ver qué teclas chocan con el sistema, modificar cada atajo y guardarlos en iCloud Drive para tus otros Mac.

## Línea de comandos

Se escribe como en WinMerge, empezando por `-` o `/`. Lo más útil:

| Opción | Significado |
| --- | --- |
| `-r`, `-f "*.c;*.h"`, `-m Quick` | Incluir subcarpetas; filtro; método (Full, Quick, Binary, Date, SizeDate, Size, Existence) |
| `-t Text` | Comparar como Text, Table, Binary, Image o Webpage |
| `-wl`, `-wm`, `-wr` | Abrir este lado en solo lectura |
| `-dl`, `-dm`, `-dr` | Mostrar esta descripción en lugar de la ruta |
| `-l`, `-c`, `-fl`, `-fm`, `-fr` | Línea, columna y panel donde empieza el cursor |
| `-ignorews:2`, `-ignorecase`, `-ignoreeol`, … | Qué ignorar; se guarda como ajuste |
| `-e`, `-x`, `-xq` | Salir con un solo Esc; salir si todo es igual, con o sin aviso |
| `-s`, `-sw`, `-s-` | Usar la ventana abierta (iniciada del mismo modo); esperar a que se cierre; abrir siempre una nueva |
| `-al`, `-am`, `-ar` | Tras comparar tres archivos, combinar automáticamente a la izquierda, al centro o a la derecha |
| `-or`, `-o` | Escribir un informe; dónde guardar el resultado |
| `-noninteractive -enableexitcode` | Sin ventanas; código 0 iguales, 1 distintos, 2 error |
| `-unpacker`, `-prediffer` | Complementos que usar |
| `-noprefs`, `-cfg name=value`, `-inifile file` | No usar los ajustes guardados; cambiar uno; guardar los ajustes en este archivo |

## Lo que falta

- Las imágenes de varias páginas no se pueden guardar en su formato. No se admiten EMF ni WMF.
- La comparación binaria no abre discos directamente.
- Los complementos de WinMerge (`.sct`, `.dll`) no funcionan aquí.
- Las opciones de menú en gris son funciones de WinMerge que aún no existen aquí.

Las [notas detalladas](../details.zh-CN.md) (en chino) describen todas las funciones, la sintaxis de los filtros y la estructura del código.

## Licencia

No se ha copiado código, iconos ni traducciones de WinMerge (GPL). Los iconos y los textos son propios.
Todavía no hay archivo de licencia: todos los derechos reservados. Puede que se añada una más adelante.
