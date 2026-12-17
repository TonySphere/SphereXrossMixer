<div align="center">
  <img src="logo.png" alt="SphereXrossMixer Logo" width="320" />
  <h1>SphereXrossMixer</h1>
  <p><strong>Mezclador flotante estilo DJ para Windows con crossfade entre aplicaciones, doble salida simultánea, transición automática y dos ediciones disponibles: Rust (v2 nueva) y Python (v1 original).</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?logo=windows&logoColor=white" alt="Windows 10/11" />
    <img src="https://img.shields.io/badge/v2-Rust%20Nativo-DEA584?logo=rust&logoColor=black" alt="Rust v2" />
    <img src="https://img.shields.io/badge/v1-Python%20Original-3776AB?logo=python&logoColor=white" alt="Python v1" />
    <img src="https://img.shields.io/badge/Licencia-MIT-9D2AFF" alt="Licencia MIT" />
  </p>
</div>

---

## 📌 Resumen del proyecto

**SphereXrossMixer** nació en **Python (`v1`)** como un mezclador de audio flotante estilo DJ para Windows. Posteriormente fue **reescrito por completo en Rust (`v2`)** con interfaz **Win32 nativa** y motor **WASAPI directo**, logrando un ejecutable más de **7 veces más liviano (~4.6 MB frente a ~35.7 MB)**, arranque instantáneo, menor consumo de memoria y nuevas funciones de control de audio e interfaz.

En la sección de **[Releases](https://github.com/TonySphere/SphereXrossMixer/releases)** puedes descargar **ambas versiones** (`Rust v2` o `Python v1`) según lo que prefieras para tu PC.

---

## 🚀 Versiones disponibles en Releases

Elige la edición que mejor se adapte a tu equipo (ambas son un único `.exe` portable, sin instalador ni dependencias externas):

* **🦀 `SphereXrossMixerRUST.exe` (v2.0.0 — Nueva / Recomendada · ~4.6 MB):** Reescrita en **Rust + Win32/GDI nativo** y **WASAPI directo**. Arranque instantáneo, consumo mínimo de RAM, tema **morado intenso y negro** con acentos **verde manzana**, selectores tipo cápsula, ícono `Xross` flotante con atajo físico **`X`**, controles independientes de volumen para **`App I` / `App D`** y barras dedicadas para el volumen de **Salida 1 (auricular)** y **Salida 2 (altavoz)** con modo mezclador DJ por **WASAPI Process Loopback**.
* **🐍 `SphereXrossMixer.exe` (v1.0.0 — Original en Python · ~35.7 MB):** Versión original en **Python** (`crossfader.pyw`) con Tkinter, `pycaw` y `pyaudiowpatch`, empaquetada con PyInstaller.

---

## 🆕 Novedades y mejoras en v2 (Rust)

* **🎨 Interfaz renovada en morado intenso, negro y verde manzana:** Diseño más delicado con esquinas redondeadas, doble búfer sin parpadeo y **selectores redondeados tipo cápsula** con menús desplegables oscuros.
* **🎧 Etiquetas claras e inicio limpio sin salidas activas:** Al abrir el programa arranca sin modificar tus salidas de Windows, mostrando **`Seleccionar auricular`** (principal, verde) y **`Seleccionar altavoz`** (secundaria, morada).
* **🎚️ Barras de volumen independientes integradas:**
  * **`App I` y `App D` (lado izquierdo):** dos controles independientes para regular el volumen de la aplicación izquierda y derecha por separado.
  * **`Sal 1` y `Sal 2` (parte inferior):** dos barras independientes con botón de silencio (`🔊` / `🔇`) y soporte de rueda del ratón (±5%) para controlar el volumen directo del dispositivo principal y del secundario sin abrir Windows.
* **⚡ Atajo físico con la tecla `X` e ícono `Xross` limpio:** Ahora puedes activar o detener la transición automática de **4 segundos** tanto haciendo clic en el ícono limpio `Xross` (sin bordes ni marco) como presionando la tecla **`X`** en el teclado.
* **🔊 Mezclador DJ nativo con WASAPI Process Loopback:** Al elegir un altavoz en la salida secundaria, Rust captura el audio por proceso y realiza la mezcla en software con baja latencia y sin sobrecarga de Python ni NumPy.
* **🪶 Binario 7 veces más pequeño y arranque instantáneo:** Pasa de ~35.7 MB (PyInstaller) a **~4.6 MB** nativos con todos los recursos (`logo.png`, `xross_btn.png`, `logo.ico`) incrustados dentro del propio `.exe`.

---

## ✨ Características compartidas (ambas versiones)

* **🎛️ Crossfade en tiempo real:** Mezcla el volumen entre dos aplicaciones activas con un deslizador flotante siempre visible (*Always on Top*). En el centro (`0`) ambas suenan al **50%**, mientras que hacia cada extremo suben gradualmente hasta el **100%** silenciendo la opuesta.
* **⚡ Transición automática `Xross` (4 s):** Cruce suave y progresivo de extremo a extremo con un solo clic (y tecla **`X`** en v2).
* **🔊 Doble salida de audio simultánea:** Cambia el dispositivo de salida predeterminado de Windows (`🔊`) y envía audio a una segunda salida (`+🔊`) mediante **WASAPI Loopback** sin instalar drivers virtuales.
* **⌨️ Controles rápidos y rueda del ratón:**
  * **Rueda del ratón:** Desliza la mezcla con precisión (y en v2 también regula las barras `App I`, `App D`, `Sal 1` y `Sal 2` al girar la rueda encima).
  * **Doble clic / Clic central:** Devuelve el crossfader al centro (`50% / 50%`).
  * **Teclas `Q` y `E`:** Envían *Play / Pause* directamente a la aplicación izquierda (`Q`) o derecha (`E`) vía WinRT.
* **📥 Minimizar a la bandeja del sistema:** Oculta la barra junto al reloj de Windows con el botón `—` y recupérala con clic o doble clic.
* **🛡️ Restauración automática al salir:** Al cerrar el programa, devuelve las aplicaciones y el dispositivo predeterminado de Windows a su estado original.

---

## ⚔️ Comparativa detallada: Rust (v2) vs. Python (v1)

| Característica | 🦀 Versión Rust (`SphereXrossMixerRUST.exe`) — **v2 Nueva** | 🐍 Versión Python (`SphereXrossMixer.exe`) — **v1 Original** |
| :--- | :--- | :--- |
| **Tecnología** | Rust + Win32/GDI nativo + crate `windows` (sin intérprete) | Python (`crossfader.pyw`) + Tkinter + `pycaw` + `pyaudiowpatch` + NumPy |
| **Tamaño del `.exe`** | **~4.6 MB** (1 solo `.exe` nativo con LTO) | **~35.7 MB** (empaquetado con PyInstaller) |
| **Rendimiento y RAM** | Arranque instantáneo, consumo mínimo de CPU/RAM, render sin parpadeo | Ligero, pero carga intérprete Python + Tkinter + NumPy |
| **Estética y controles** | Morado intenso + negro + verde manzana, selectores cápsula, ícono `Xross` libre | Tema oscuro básico con combobox estándar de Tkinter |
| **Atajo de teclado `X`** | ✅ Tecla **`X`** + clic para cruce de 4 s | ❌ Solo clic en `Xross` |
| **Volumen por app (`App I` / `App D`)** | ✅ Dos barras independientes dedicadas | ❌ Solo mediante el crossfader |
| **Volumen de dispositivos (`Sal 1` / `Sal 2`)** | ✅ Dos barras independientes con mute (`IAudioEndpointVolume`) | ❌ Requiere abrir el mezclador de Windows |
| **Inicio de salidas** | Arranca limpio (`Seleccionar auricular` / `Seleccionar altavoz`) | Selecciona automáticamente el dispositivo predeterminado |
| **Doble salida (`+🔊`)** | WASAPI nativo + Process Loopback en hilo Rust sin GIL | PyAudioWPatch + remuestreo NumPy en Python |

---

## 📥 Descarga e instalación

1. Ve a la sección **[Releases](https://github.com/TonySphere/SphereXrossMixer/releases)** a la derecha de esta página.
2. Descarga la versión que prefieras:
   * **`SphereXrossMixerRUST.exe`** *(v2.0.0 — Recomendada)*
   * **`SphereXrossMixer.exe`** *(v1.0.0 — Python original)*
3. Ejecútalo con doble clic (si Windows SmartScreen muestra un aviso por ser una app independiente, haz clic en *Más información > Ejecutar de todas formas*).

---

## 🎮 Guía rápida de uso

| Acción | Cómo hacerlo |
| :--- | :--- |
| **Elegir salidas de audio** | Selecciona tu salida principal en **`Seleccionar auricular`** (`🔊`) y, si quieres doble salida, tu salida secundaria en **`Seleccionar altavoz`** (`+🔊`). |
| **Elegir aplicaciones** | Usa los dos selectores laterales tipo cápsula y pulsa `↻` si abriste una app nueva. |
| **Mover el crossfader** | Arrastra la perilla, haz clic en la pista o gira la **rueda del ratón**. |
| **Centrar mezcla (50% / 50%)** | Haz **doble clic** o **clic con la rueda** sobre la pista deslizadora. |
| **Transición automática (4 s)** | Haz clic en el ícono **`Xross`** o presiona la tecla **`X`** *(v2)*. |
| **Volumen individual `App I` / `App D`** | Usa las dos barras del lado izquierdo (arrastre o rueda del ratón) *(v2)*. |
| **Volumen de dispositivos `Sal 1` / `Sal 2`** | Usa las dos barras inferiores o sus botones de silencio (`🔊` / `🔇`) *(v2)*. |
| **Play / Pause por app** | Con la ventana activa, presiona **`Q`** (izquierda) o **`E`** (derecha). |
| **Mover o redimensionar** | Arrastra desde la barra superior o estira desde la esquina inferior derecha (`◢`). |

---

## 🛠️ Estructura del repositorio y compilación

```text
SphereXrossMixer/
├── SphereXrossMixer-Rust/   # 🦀 Código fuente completo de la v2 en Rust
│   ├── src/
│   │   ├── main.rs          # Ventana Win32, UI cápsula, eventos y bandeja
│   │   ├── audio.rs         # Motor WASAPI, Process Loopback, IPolicyConfig y WinRT
│   │   └── theme.rs         # Paleta morado/negro/verde manzana y dibujo GDI
│   ├── assets/              # logo.png, logo.ico y xross_btn.png embebidos
│   ├── build.rs             # Enlaza logo.ico como recurso Win32
│   ├── Cargo.toml
│   └── Cargo.lock
├── crossfader.pyw           # 🐍 Código fuente original de la v1 en Python
├── logo.png / logo.ico / xross_btn.png
└── README.md
```

### Compilar Versión Rust (v2)
**Requisitos:** Rust (MSVC toolchain en Windows) y Windows SDK (`rc.exe`).
```powershell
cd SphereXrossMixer-Rust
cargo build --release
```
El binario final queda en `target\release\SphereXrossMixer.exe` (sin dependencias externas).

### Compilar Versión Python (v1)
**Requisitos:** Python 3.x y las dependencias de audio/UI:
```powershell
pip install pycaw comtypes pyaudiowpatch numpy pystray pillow winrt-Windows.Media.Control winrt-Windows.Foundation pyinstaller
python -m PyInstaller --noconsole --onefile --icon=logo.ico --add-data "logo.png;." --add-data "xross_btn.png;." --name "SphereXrossMixer" crossfader.pyw
```

---

<div align="center">
  <p>Desarrollado por <strong>TonySphere</strong></p>
</div>
