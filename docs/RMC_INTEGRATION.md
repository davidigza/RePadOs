# RMC.3B–4B | Integración gráfica y de audio

La sesión con Weston, DRM y entrada táctil virtual pasó en Debian ARM64. Consulta el [registro de Multimedia Alpha 1](validation/multimedia-alpha1.md) y sus límites. Una comprobación estática válida significa que las fuentes revisadas siguen presentes. Ninguna salida del script autoriza un arranque físico ni acredita la reproducción de contenido.

## Repetición local

Python 3.11 o posterior y Git. Desde la raíz del proyecto ejecutar

```sh
python3 scripts/task_log.py rmc-integration-source python3 -IB scripts/rmc-integration.py source
python3 scripts/task_log.py rmc-integration-tests python3 -IB scripts/rmc-integration-test.py
```

El primer comando compara los archivos relevantes de Orchard e ipad-nixos con las revisiones fijadas en el script. Las comprobaciones de Rust buscan declaraciones concretas y requieren revisión si cambian. Las pruebas usan datos sintéticos.

## RMC.3B | Sesión aislada

En el invitado Debian ARM64 preparar Weston con Pixman, una sesión local de usuario sin privilegios, Python 3, wayland-utils, pulseaudio-utils y PipeWire con pipewire-pulse. Incluir una salida HDA virtual. Ejecutar dentro de esa sesión con las variables de Wayland heredadas, sin redirección de audio. Transferir únicamente el script de comprobación y el registrador al árbol de prueba del invitado.

```sh
python3 scripts/task_log.py rmc-integration-session python3 -IB scripts/rmc-integration.py guest
```

El código de salida 0 indica que el sondeo encontró interfaces Wayland, una referencia a XRGB8888 y una posible salida de audio. El código 1 señala comprobaciones negativas y el 2 un entorno o comando no disponible. El sondeo evita registrar nombres de dispositivos. Una variante del formato textual de wayland-info podría dar un falso negativo. No determina si se oye el audio, si hay entrada táctil ni si existe aceleración. El control de plataforma descarta macOS y root, pero no identifica máquinas virtuales. Solo ejecutar en la VM desechable.

El compositor Rust expone foco, cancelación de entrada, regiones dañadas y superficies RGBA opacas en system/repados-compositor/src y system/repados-surface/src. La ruta de pantalla de shell/repados-ui/src/main.rs abre el framebuffer. No se encontró un servidor xdg-shell en esas fuentes. Chrome requiere un compositor Wayland externo durante la prueba. Weston deberá controlar la pantalla. Prototipar una ventana cliente independiente para la interfaz de RePadOS, con wl_shm y xdg-shell. No entregar el framebuffer ni descriptores privilegiados a Chrome.

Una superficie de 2048 × 1536 × 4 ocupa exactamente los 12 MiB permitidos por SurfaceLayout. Para XRGB8888 little-endian escribir B, G, R, X a partir de RGBA opaco. Verificar rojo, azul, orientación, stride y escalado. Reutilizar cada búfer tras wl_buffer.release. Medir por separado tres superficies de 36 MiB en total, el compositor, el navegador y las colas de vídeo. Ensayar inicio, foco, cancelación táctil, vuelta a inicio, cierre y recuperación ante caída. Conservar la ruta de recuperación local. Medir audio y fotogramas con el ensayo de vídeo claro antes de EME.

## RMC.4A | Evidencia para J81

- Orchard 505f4f45dc71fb594dd62b1cb8287e405de40708, devices/j81/device.toml. El proyecto declara pantalla adbe, táctil y altavoces MAX98721 sobre MCA3 operativos. Declara gpu_desktop y video_decode_hevc ausentes. No confirma decodificación H.264 en RePadOS. Revisar la mitigación de bloqueo de Typhoon documentada en support antes de plantear pruebas. No cambiar registros ni parámetros experimentales automáticamente.
- ipad-nixos e34f8b6bfdbc302f010a7f41d10e7e77535613ef, kernel/default.nix y nixos/ipad-air2-floe.nix. Revisar simpledrm y la separación de sesión sin privilegios de Floe. Suponer renderizado por software hasta medir otra cosa. No adoptar la posibilidad de raíz en almacenamiento interno mencionada por ese proyecto.
- Revisar por separado licencias, configuración del kernel y DT, control DRM/KMS de pantalla, entrada, ALSA/ASoC y límites seguros del amplificador. Las pruebas de QEMU cubren dispositivos virtuales. La ruta real de J81 sigue sin validar. No copiar código propietario ni componentes de Chrome en una imagen distribuible.

## RMC.4B | Condiciones previas

Exigir resultados reproducibles del invitado, presupuestos de RAM y espacio descomprimido, aislamiento del navegador, manifiesto con hashes y revisión de una imagen nueva solo en RAM. Verificar que la raíz temporal no monta ni escribe el almacenamiento interno, que existe una salida de recuperación documentada y que los artefactos protegidos conservan sus hashes. Detenerse antes de cualquier envío a hardware hasta recibir autorización explícita.
