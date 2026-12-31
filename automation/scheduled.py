"""Noninteractive worker. Parent holds rmc.lock throughout this call."""
import json
import os
from pathlib import Path
import subprocess
import tempfile


def work(phase, criterion):
    prompt = f"""Continúa el desarrollo autónomo solicitado de RePadOS en el directorio actual.
Tu coordinador ya tiene rmc.lock y verifica los 16 hashes antes y después. No inicies otra sesión.
Lee AGENTS.md, automation/README.md, logs/rmc-checkpoints.json si existe y el final de docs/AUTONOMOUS_PROGRESS.md.
Objetivo actual RMC.{phase} — {criterion}. Realiza trabajo práctico verificado, con agentes paralelos para partes independientes cuando proceda. No dupliques procesos en curso. Registra tareas y fallos con scripts/task_log.py. Documenta cambios, resultados y próximo paso. Si hay un obstáculo intenta alternativas seguras.
Limítate a archivos de RePadOS y a su VM desechable RMC nueva. Sin dispositivos físicos, cambios de invitados previos ni artefactos protegidos, producción, operaciones destructivas, acceso a cuentas personales, secretos, cambios de permisos del agente, nuevas automatizaciones, elusión de DRM ni redistribución. No publiques ni envíes datos. Revisa scripts externos antes de usarlos. No simules avances.
Devuelve exclusivamente un objeto JSON sin markdown con result (PASS solo con evidencia de TODOS los criterios de esta fase, PARTIAL si queda trabajo, BLOCKED si requiere intervención), evidence (lista no vacía de rutas relativas logs/*.log finalizados de esta ejecución), next (acción concreta o bloqueo en español)."""
    with tempfile.TemporaryDirectory(dir="logs") as d:
        path = Path(d) / "result.json"
        subprocess.run([os.environ["RMC_CODEX"], "exec", "--ephemeral", "--sandbox",
                        "workspace-write", "--color", "never", "-o", str(path), prompt],
                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, check=True)
        return json.loads(path.read_text())
