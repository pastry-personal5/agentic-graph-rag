"""Benchmark synthetic retrieval in an isolated Neo4j process."""
import ast
import base64
import json
import math
from pathlib import Path
import statistics
import struct
import sys
import time
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from test_neo4j import disposable_neo4j

ROOT = Path("target/m18-encoder-research")
N = 100_000
DIM = 384


def original_vectors():
    manifest = json.loads((ROOT / "manifest.json").read_text())
    with zipfile.ZipFile(ROOT / "results/dinov2-reference-coreml-cpu-gpu.npz") as archive:
        data = archive.read("embeddings.npy")
    # Read the recorded NumPy v1 float32 matrix using the standard library.
    # This pilot needs no additional Python packages.
    assert data[:8] == b"\x93NUMPY\x01\x00"
    offset = struct.unpack_from("<H", data, 8)[0] + 10
    header = ast.literal_eval(data[10:offset].decode())
    assert header["shape"] == (len(manifest), DIM)
    assert header["descr"] == "<f4" and not header["fortran_order"]
    floats = struct.unpack_from(f"<{len(manifest) * DIM}f", data, offset)
    originals = [
        floats[i * DIM:(i + 1) * DIM]
        for i, row in enumerate(manifest)
        if row["variant"] == "original"
    ]
    assert len(originals) == 96
    return originals


def benchmark(root):
    settings = json.loads((root / "app/global_config.yaml").read_text())["config"]["backend"]["neo4j"]
    url = f"http://127.0.0.1:{settings['port']}/db/neo4j/query/v2"
    auth = base64.b64encode(f"neo4j:{settings['password']}".encode()).decode()
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def query(statement, **params):
        body = {"statement": "CYPHER 25 " + statement, "parameters": params}
        req = urllib.request.Request(
            url,
            data=json.dumps(body).encode(),
            headers={"Authorization": f"Basic {auth}", "Content-Type": "application/json"},
        )
        with opener.open(req, timeout=120) as response:
            payload = json.load(response)
        if payload.get("errors"):
            raise RuntimeError(payload["errors"])
        return payload.get("data", {}).get("values", [])

    def timed(statement, **params):
        started = time.perf_counter()
        rows = query(statement, **params)
        return rows, (time.perf_counter() - started) * 1000

    server = query("CALL dbms.components() YIELD versions, edition RETURN versions, edition")
    score_probe = query("""RETURN vector.similarity.cosine([1.0,0.0],[-1.0,0.0]),
        vector.similarity.cosine([1.0,0.0],[0.0,1.0]),
        vector.similarity.cosine([1.0,0.0],[1.0,0.0])""")
    assert score_probe == [[0.0, 0.5, 1.0]]
    print("server", server, flush=True)
    print("score probe", score_probe, flush=True)
    try:
        native_probe = query("""CREATE (n:Probe {v:vector([1.0,0.0],2,FLOAT32)})
            RETURN vector.similarity.cosine(n.v,[1.0,0.0])""")
        print("native property probe", native_probe, flush=True)
    except RuntimeError as err:
        native_probe = None
        print("native property unavailable", str(err)[:400], flush=True)
    query("MATCH (n:Probe) DETACH DELETE n")
    for sql in [
        "CREATE CONSTRAINT bench_embedding_id FOR (e:BenchEmbedding) REQUIRE e.id IS UNIQUE",
        "CREATE CONSTRAINT bench_media_id FOR (m:BenchMedia) REQUIRE m.id IS UNIQUE",
        "CREATE INDEX bench_account FOR (c:BenchCopy) ON (c.account_id)",
    ]:
        query(sql)
    query("CALL db.awaitIndexes(60)")
    centers = original_vectors()
    started = time.monotonic()
    # 96 licensed-image embedding centroids; deterministic pseudo-random perturbation.
    # 2% stale vectors and multi-account memberships, including a correlated 1% scope.
    statement = """
      UNWIND range($lo,$hi) AS i
      WITH i, i % size($centers) AS cluster, (i*7919)%10000 AS bucket
      WITH i,cluster,bucket, $centers[cluster] AS c
      WITH i,cluster,bucket, [j IN range(0,383) |
        c[j] + 0.05 * sin(toFloat((i+1)*(j+11))*0.127831)] AS v
      WITH i,cluster,bucket,v,sqrt(reduce(n=0.0,x IN v | n+x*x)) AS norm
      CREATE (m:BenchMedia {id:i,kind:'photo'})
      CREATE (e:BenchEmbedding {id:i,current:i%50<>49,values:[x IN v | x/norm]})-[:BENCH_FOR]->(m)
      CREATE (:BenchCopy {account_id:'all'})-[:BENCH_COPY_OF]->(m)
      FOREACH (_ IN CASE WHEN bucket<1000 THEN [1] ELSE [] END |
        CREATE (:BenchCopy {account_id:'ten'})-[:BENCH_COPY_OF]->(m))
      FOREACH (_ IN CASE WHEN bucket<100 THEN [1] ELSE [] END |
        CREATE (:BenchCopy {account_id:'one'})-[:BENCH_COPY_OF]->(m))
      FOREACH (_ IN CASE WHEN bucket<10 THEN [1] ELSE [] END |
        CREATE (:BenchCopy {account_id:'pointone'})-[:BENCH_COPY_OF]->(m))
      FOREACH (_ IN CASE WHEN cluster=0 THEN [1] ELSE [] END |
        CREATE (:BenchCopy {account_id:'cluster'})-[:BENCH_COPY_OF]->(m))
      RETURN count(e)
    """
    for lo in range(0, N, 1000):
        assert query(statement, lo=lo, hi=lo + 999, centers=centers) == [[1000]]
        if lo % 20000 == 0:
            print(f"loaded {lo + 1000}/{N}", flush=True)
    insert_seconds = time.monotonic() - started
    print(f"insert {insert_seconds:.1f}s", flush=True)
    started = time.monotonic()
    query("""CREATE VECTOR INDEX bench_vector FOR (e:BenchEmbedding) ON e.values WITH [e.current]
          OPTIONS {indexConfig:{`vector.dimensions`:384,`vector.similarity_function`:'cosine'}}""")
    query("CALL db.awaitIndexes(120)")
    population_seconds = time.monotonic() - started
    index = query("""SHOW VECTOR INDEXES YIELD id,name,state,indexProvider,options
        RETURN id,name,state,indexProvider,options""")
    assert len(index) == 1 and index[0][2] == "ONLINE"
    print("index", index, "population", population_seconds, flush=True)
    # Both the exact baseline and ANN query return compact IDs and scores.
    exact_all = """MATCH (e:BenchEmbedding)-[:BENCH_FOR]->(m:BenchMedia)
      WHERE e.current AND e.id<>$anchor
      WITH m.id AS id,vector.similarity.cosine(e.values,$v) AS score
      RETURN id,score ORDER BY score DESC,id LIMIT 240"""
    exact_scope = """MATCH (c:BenchCopy {account_id:$scope})-[:BENCH_COPY_OF]->(m:BenchMedia)<-[:BENCH_FOR]-(e:BenchEmbedding)
      WHERE e.current AND e.id<>$anchor
      WITH DISTINCT m.id AS id,vector.similarity.cosine(e.values,$v) AS score
      RETURN id,score ORDER BY score DESC,id LIMIT 240"""
    ann = """MATCH (e:BenchEmbedding)
      SEARCH e IN (VECTOR INDEX bench_vector FOR $v WHERE e.current=true LIMIT $limit)
      SCORE AS approx
      MATCH (e)-[:BENCH_FOR]->(m:BenchMedia)
      WHERE e.id<>$anchor AND ($scope='all' OR EXISTS { MATCH (c:BenchCopy {account_id:$scope})-[:BENCH_COPY_OF]->(m) })
      WITH m.id AS id,vector.similarity.cosine(e.values,$v) AS score
      RETURN id,score ORDER BY score DESC,id LIMIT 240"""
    scopes = ["all", "ten", "one", "pointone", "cluster"]
    anchors = [0, 96, 192] + [(i * 2777) % N for i in range(1, 28)]
    results = []
    for scope in scopes:
        eligible = query("""MATCH (c:BenchCopy {account_id:$scope})-[:BENCH_COPY_OF]->(:BenchMedia)<-[:BENCH_FOR]-(e:BenchEmbedding)
            WHERE e.current RETURN count(e)""", scope=scope)[0][0]
        print("scope", scope, "eligible", eligible, flush=True)
        for anchor in [288, *anchors]:
            vector = query("MATCH (e:BenchEmbedding {id:$anchor}) RETURN e.values", anchor=anchor)[0][0]
            args = {"anchor": anchor, "v": vector, "scope": scope}
            exact, exact_ms = timed(exact_all if scope == "all" else exact_scope, **args)
            exact_ids = [item for item, _ in exact]
            for cap in (240, 960, 3840):
                found, ms = timed(ann, **args, limit=cap)
                ids = [item for item, _ in found]
                r48 = recall(exact_ids[:48], ids[:48])
                r240 = recall(exact_ids, ids)
                assert len(ids) == len(set(ids)) and anchor not in ids
                assert all(item % 50 != 49 for item in ids)
                if anchor == 288:
                    continue
                results.append({
                    "scope": scope, "eligible": eligible, "anchor": anchor, "cap": cap,
                    "exact_ms": exact_ms, "ann_ms": ms, "count": len(found), "r48": r48, "r240": r240,
                })
        for cap in (240, 960, 3840):
            group = [row for row in results if row["scope"] == scope and row["cap"] == cap]
            print(scope, cap,
                  "recall48", round(statistics.mean(row["r48"] for row in group), 3),
                  "recall240", round(statistics.mean(row["r240"] for row in group), 3),
                  "mean count", round(statistics.mean(row["count"] for row in group), 1),
                  "median/p95 ANN ms", percentiles(group, "ann_ms"),
                  "median/p95 exact ms", percentiles(group, "exact_ms"), flush=True)

    def size(path):
        return sum(file.stat().st_size for file in path.rglob("*") if file.is_file())

    database = root / "data/databases/neo4j"
    index_root = database / "schema/index"
    sizes = {
        "database_bytes": size(database),
        "schema_index_bytes": size(index_root),
        "vector_index_bytes": size(index_root / index[0][3] / str(index[0][0])),
    }
    report = {
        "server": server, "score_probe": score_probe, "native_property_probe": native_probe,
        "insert_seconds": insert_seconds, "population_seconds": population_seconds,
        "index": index, "sizes": sizes, "results": results,
    }
    (ROOT / "retrieval-pilot-results.json").write_text(json.dumps(report, indent=2))
    print("sizes", sizes, flush=True)


def recall(exact, approximate):
    return len(set(exact) & set(approximate)) / max(1, len(exact))

def percentiles(rows, field):
    values = sorted(row[field] for row in rows)
    return round(statistics.median(values), 1), round(values[math.ceil(0.95 * len(values)) - 1], 1)


if __name__ == "__main__":
    with (ROOT / "retrieval-pilot-server.log").open("w") as log:
        with disposable_neo4j(log) as (_, root):
            benchmark(root)
