"""One isolated Neo4j process per integration scenario. A failed start is
retried on fresh ports, because parallel suites can race for a free port."""

ATTEMPTS = 3

import base64
import contextlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import urllib.request
import uuid


def installation():
    home = Path(os.environ.get("AGR_TEST_NEO4J_HOME", "/opt/homebrew/opt/neo4j/libexec")).resolve()
    if not (home / "conf/neo4j.conf").is_file() or not shutil.which("neo4j") or not shutil.which("neo4j-admin"):
        raise RuntimeError("Neo4j Community installation and CLI required")
    return home


def launch(log, home, extra=""):
    """Start one private server and wait until it answers. A failed start
    stops what it started and removes its root before re-raising."""
    root = Path(tempfile.mkdtemp(prefix="agentic-m37-", dir="/private/tmp"))
    for name in ("app", "conf", "data", "logs", "run", "import", "plugins"):
        (root / name).mkdir(mode=0o700)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
        with socket.socket() as bolt:
            bolt.bind(("127.0.0.1", 0))
            bolt_port = bolt.getsockname()[1]
    password = "Synthetic-" + uuid.uuid4().hex
    settings = {
        "password": password, "host": "127.0.0.1", "port": port,
        "home": str(home), "conf": str(root / "conf"), "data": str(root / "data"),
        "logs": str(root / "logs"), "pid_file": str(root / "run/neo4j.pid"),
    }
    config = root / "app/global_config.yaml"
    config.write_text(json.dumps({"config": {"backend": {"neo4j": settings}}}))
    config.chmod(0o600)
    # Never copy a site's active database config. Every service directory is disposable.
    conf = root / "conf/neo4j.conf"
    conf.write_text(f"""server.directories.data={root / 'data'}
server.directories.logs={root / 'logs'}
server.directories.run={root / 'run'}
server.directories.import={root / 'import'}
server.directories.plugins={root / 'plugins'}
server.default_listen_address=127.0.0.1
server.http.enabled=true
server.http.listen_address=127.0.0.1:{port}
server.http.advertised_address=127.0.0.1:{port}
server.https.enabled=false
server.bolt.enabled=true
server.bolt.listen_address=127.0.0.1:{bolt_port}
server.bolt.advertised_address=127.0.0.1:{bolt_port}
dbms.security.auth_enabled=true
server.memory.heap.initial_size=256m
server.memory.heap.max_size=512m
server.memory.pagecache.size=128m
{extra}""")
    for name in ("server-logs.xml", "user-logs.xml", "neo4j-admin.conf"):
        source = home / "conf" / name
        if source.is_file() and name.endswith(".xml"):
            shutil.copyfile(source, root / "conf" / name)
    env = dict(os.environ, NEO4J_CONF=str(root / "conf"), AGR_FIXTURE_SETTINGS=str(root / "app"))
    # Upgrade and fault scenarios control their own inputs.
    for name in ("AGR_FIXTURE_BACKUP", "AGR_FIXTURE_INTERRUPT", "AGR_FIXTURE_EXPORT"):
        env.pop(name, None)
    started = False
    try:
        subprocess.run(["neo4j-admin", "dbms", "set-initial-password", password], env=env,
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=60)
        subprocess.run(["neo4j", "start"], env=env, stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=120)
        started = True
        deadline = time.monotonic() + 60
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        authorization = base64.b64encode(f"neo4j:{password}".encode()).decode()
        request = urllib.request.Request(
            f"http://127.0.0.1:{port}/db/neo4j/query/v2",
            data=b'{"statement":"RETURN 1"}',
            headers={"Authorization": f"Basic {authorization}", "Content-Type": "application/json"},
        )
        while time.monotonic() < deadline:
            try:
                with opener.open(request, timeout=1) as response:
                    if json.load(response).get("data", {}).get("values") == [[1]]:
                        break
            except OSError:
                time.sleep(0.25)
        else:
            raise RuntimeError("disposable Neo4j did not become ready")
        return env, root
    except BaseException:
        if started or (root / "run/neo4j.pid").exists():
            stop(root, env, log)
        shutil.rmtree(root, ignore_errors=True)
        raise


@contextlib.contextmanager
def disposable_neo4j(log, extra=""):
    home = installation()
    for attempt in range(ATTEMPTS):
        try:
            env, root = launch(log, home, extra)
            break
        except (RuntimeError, subprocess.SubprocessError):
            # Parallel suites can pick the same free port; try again with new ones.
            if attempt == ATTEMPTS - 1:
                raise
    try:
        yield env, root
    finally:
        # A failed start can have left a PID file; stop only this private service.
        if (root / "run/neo4j.pid").exists():
            stop(root, env, log)
        shutil.rmtree(root)


def stop(root, env, log):
    """Kill the private service: its data is deleted next, so a graceful
    shutdown would only spend time checkpointing it."""
    pid_file = root / "run/neo4j.pid"
    try:
        pid = int(pid_file.read_text().strip())
        command = subprocess.run(["ps", "-o", "command=", "-p", str(pid)],
                                 capture_output=True, text=True).stdout
    except (OSError, ValueError):
        pid, command = None, ""
    # The PID file can outlive its process; never signal a process outside this root.
    if pid and str(root / "conf") in command:
        os.kill(pid, signal.SIGKILL)
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.05)
        raise RuntimeError(f"could not stop disposable Neo4j at {root}")
    stopped = subprocess.run(["neo4j", "stop"], env=env, stdout=log,
                             stderr=subprocess.STDOUT, timeout=120)
    if stopped.returncode and pid_file.exists():
        raise RuntimeError(f"could not stop disposable Neo4j at {root}")
