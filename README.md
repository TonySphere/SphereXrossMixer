<div align="center">
  <img src="logo.png" alt="SphereXrossMixer Logo" width="320" />
  <h1>SphereXrossMixer</h1>
  <p><strong>Mezclador flotante estilo DJ para Windows con crossfade entre aplicaciones, doble salida simultánea y transición automática.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?logo=windows&logoColor=white" alt="Windows" />
    <img src="https://img.shields.io/badge/Python-3.x-3776AB?logo=python&logoColor=white" alt="Python" />
    <img src="https://img.shields.io/badge/Licencia-MIT-7C3AED" alt="Licencia" />
  </p>
</div>

---

## ✨ Características principales

* **🎛️ Crossfade en tiempo real:** Mezcla el volumen entre dos aplicaciones activas con un deslizador flotante siempre visible (*Always on Top*). En el centro (`0`) ambas suenan al **50%**, mientras que hacia cada extremo suben gradualmente hasta el **100%** silenciendo la opuesta.
* **⚡ Botón `Xross` automático:** Realiza una transición suave y progresiva de extremo a extremo durante **4 segundos** con un solo clic.
* **🔊 Doble salida de audio simultánea:** Cambia el dispositivo de salida predeterminado de Windows al instante (`🔊`) y duplica el sonido hacia un segundo periférico (`+🔊`) mediante captura WASAPI Loopback de baja latencia sin instalar drivers virtuales.
* **⌨️ Controles rápidos y rueda del ratón:**
  * **Rueda del ratón:** Desliza la mezcla con precisión sin necesidad de hacer clic.
  * **Doble clic / Clic central:** Devuelve el deslizador al centro (`50% / 50%`).
  * **Teclas `Q` y `E`:** Envían *Play / Pause* directamente a la aplicación izquierda (`Q`) o derecha (`E`).
* **📥 Minimizar a la bandeja del sistema:** Oculta la barra junto al reloj de Windows con el botón `—` y recupérala con doble clic.
* **🛡️ Restauración automática al salir:** Al cerrar el programa, devuelve todas las aplicaciones y el dispositivo predeterminado de Windows exactamente a su estado original.

---

## 📥 Descarga e instalación

### Usar el ejecutable
No necesitas instalar Python ni dependencias:
1. Ve a la sección **[Releases](https://github.com/TonySphere/SphereXrossMixer/releases)** a la derecha de esta página.
2. Descarga **`SphereXrossMixer.exe`**.
3. Ejecútalo con doble clic (si Windows SmartScreen muestra un aviso por ser una app independiente, haz clic en *Más información > Ejecutar de todas formas*).


## 🎮 Guía rápida de uso

| Acción | Cómo hacerlo |
| :--- | :--- |
| **Elegir aplicaciones** | Usa los dos menús desplegables laterales y pulsa `↻` si abriste una app nueva. |
| **Mover el crossfader** | Arrastra la perilla, haz clic en la pista o gira la **rueda del ratón**. |
| **Centrar mezcla (50% / 50%)** | Haz **doble clic** o **clic con la rueda** sobre la pista deslizadora. |
| **Transición automática (4s)** | Haz clic en el botón **`Xross`** debajo de la barra. |
| **Play / Pause por app** | Con la ventana activa, presiona **`Q`** (izquierda) o **`E`** (derecha). |
| **Mover o redimensionar** | Arrastra desde la barra superior o estira desde la esquina inferior derecha (`◢`). |

---

<div align="center">
  <p>Desarrollado por <strong>TonySphere</strong></p>
</div>
