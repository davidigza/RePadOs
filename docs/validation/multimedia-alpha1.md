# RePadOS Multimedia Alpha 1

## Qué funciona en la VM

Debian 13.8 ARM64, QEMU 11.1.2, tres CPU, 2048 MiB y sin swap. Dos perfiles de prueba independientes. El control HVF usa el M4 y la emulación TCG usa Cortex-A53 sin atomics ni asimddp. Ninguno reproduce la GPU, el controlador de audio, la temperatura ni el rendimiento de Typhoon.

- Chrome Stable 159.0.8154.112 está en una capa privada desechable. Los procesos de renderizado de ambas pruebas cortas tenían NoNewPrivs y seccomp en modo 2. Evidencias locales terminadas en 2d05bcfe y 5669aee6.
- El vídeo cifrado de [Shaka Angel One](https://github.com/shaka-project/shaka-player/blob/main/demo/common/assets.js) se reprodujo en las dos VM con el cliente oficial, el servidor de demostración de Widevine y Shaka Player 5.4.0. Se exigieron un evento encrypted, mediaKeys, com.widevine.alpha, seis segundos y más de 30 fotogramas presentados. El número total fue 162 en HVF y 156 al repetir TCG tras una carrera de limpieza del perfil. Véanse logs/*eme-demo-d203a2f4.log y logs/*eme-repeat-tcg-2adab2e1.log. Prueba de vídeo sin pista de audio. Netflix, Disney+ y Prime Video siguen sin probarse.
- [Inicio](../../logs/rmc2a-vm/cinema2/home.png) y [reproductor](../../logs/rmc2a-vm/cinema2/video.png) son capturas reales de la VM sin red. El controlador multitáctil virtual de QEMU abrió el clip local y volvió al inicio. El supervisor Rust repuso Chrome tras interrumpir su proceso hijo en esta VM. Comprobaciones de Wayland y salida virtual en logs/*cinema-wayland-ae88da03.log. Recuperación en logs/*cinema-recovery-417df393.log. El backend de audio es silencioso. Se midió señal digital y queda pendiente validar sonido físico.

## Repetición aislada

Usar los archivos privados verificados en automation/README.md. Cada arranque exige un nombre nuevo. Usar scripts/task_log.py para registrar los comandos. No montar discos previos ni abrir archivos de VM activas.

1. Preparar la ISO de pruebas con python3 automation/cinema.py en un entorno limpio. Las ISO existentes se conservan. Tras cualquier cambio en los archivos de entrada, usar otra salida o un directorio de trabajo limpio y volver a verificar los contenidos. La primera ISO local usaba el analizador antiguo de formatos. La comprobación de Wayland se repitió con el analizador que reconoce XR24.
2. En un terminal ejecutar python3 scripts/rmc-vm.py boot uiNew --base alpha1net --cpu hvf --cinema. En otro, python3 automation/probe.py uiNew cinema. La VM no tiene red. Se usa una sesión de usuario en tty1 dentro de la VM con Weston, DRM y Pixman.
3. Obtener una captura con python3 automation/cinema_input.py uiNew screen y comprobar su geometría. En la disposición probada de 1280 × 800, enviar tap 206 590 1280 800 al mismo script en lugar de screen, capturar y volver con tap 78 100 1280 800. Solo el socket privado de QEMU recibe la entrada.
4. Apagar con python3 scripts/rmc-vm-console.py uiNew @off y comprobar la salida del proceso. Conservar la base apagada.
5. Para EME se requiere la distribución de Shaka indicada en research/multimedia/eme/authorized.py. Instalar exclusivamente bajo logs/alpha1-shaka con scripts npm desactivados y versión 5.4.0. Verificar el SHA-256 del JS compilado antes de usarlo. Construir con python3 automation/eme.py. En una nueva VM con --eme --provision usar @setup y python3 automation/probe.py NOMBRE eme. El contacto de red se limita a la prueba autorizada y su aprovisionamiento. No registrar tráfico, claves ni perfiles. Apagar con @off.

## Imagen J81 y recuperación

El artefacto de diagnóstico se prepara con sh automation/build-diagnostic.sh y se verifica reconstruyéndolo en memoria. Solo varía usr/bin/repados-ui respecto a la versión protegida. El panel Cinema comprueba la presencia de dispositivos y ejecutables. No contiene Chrome ni Widevine y no habilita audio. Mantener todos los archivos de arranque en local. Nunca distribuir las imágenes privadas.

El kernel protegido 7.3.0-rc1 usa simpledrm y los componentes de sonido son módulos. El árbol de la imagen carece de la ruta completa de altavoces. El árbol de Orchard fijado en 16d52905a4358a96e1f07d8fab2729418379ee55 usa MCA3 de T7001 y dos MAX98721. La versión original activa ANS y PCIe. No incorporarla directamente. scripts/rmc-orchard-dt.sh genera una prueba separada con ANS, PCIe, MCA3 y amplificadores desactivados. El compilador advierte sobre las direcciones de ans-firmware y del bus 20c000000. El DTB de investigación queda fuera de cualquier imagen de arranque.

Si falla una verificación, descartar la candidatura sin alterar la referencia. Para VMs detener solo el invitado de prueba mediante @off. No hay paso físico autorizado. Para una propuesta posterior revisar [recuperación J81](../j81.md#recovery) y [procedimiento de la Alpha](alpha-r1.md#manual-validation-gate-and-rollback), obtener autorización expresa y preservar siempre iPadOS. Nunca restaurar, flashear ni montar el almacenamiento interno en escritura.
