# Local captions and Qt integration

Status: Archived

P1-M1 research, 2026-12-12. The Mac has the Qt toolchain used by the reference projects. The installed vision model needs a compatibility decision before the exact `bu` caption path can work with it.

## R3. From image to description

### Trace through the local projects

1. **Prepare the input.** In `~/work/bu`, `qml/page-driver.js` provides a JPEG preview. `assets/prompts/describe.yaml` requests a short caption and longer detail about visible objects, spatial relationships, readable text, people and setting. The prompt asks for a JSON object. It does not retrieve a description written by the owner in Google Photos.
2. **Run the model.** `crates/buddi-ollama/src/describer.rs` warms the model, then passes one text part and one JPEG to `alt-ai` using its local Ollama profile. The worker applies time and response bounds and checks the final outcome. `scripts/run-ollama.sh` disables cloud use and binds to loopback.
3. **Check the reply.** `crates/buddi-ollama/src/wire.rs` accepts bare or singly fenced JSON, validates the caption and reads the detail string. The profile accepts text output only. [Ollama's general structured output support](https://docs.ollama.com/capabilities/structured-outputs) does not establish schema enforcement through this connector.
4. **Reuse the result.** `crates/buddi-store/src/descriptions.rs` indexes a photo's description by photo ID and provenance, including model and prompt hash. For a graph, include the precise image rendition digest, model digest, preprocessing, settings and extraction schema revision. Track which claims depended on each result so a corrected caption can invalidate those claims.

The historical caption trial in `~/work/bu/docs/archive/phases/phase-1/milestone-01-research-findings.md`, R2, reported valid JSON on eight of eight photos with Qwen and a 1.3-second warm one-pass time. That small test supports investigating one caption-and-detail request per image. It did not measure triple accuracy or throughput for a whole library.

**Which version?** `bu` (HEAD `aa0b642ca2bf`) references vendored `alt-ai` 1.2.1. The `~/work/alt-ai` checkout had uncommitted changes identifying itself as 1.3.0, while HEAD `fef9031e6987` declared 1.2.1. Both copies of `src/connector/ollama/local.rs` were byte-for-byte identical. See also `~/work/alt-ai/docs/user-guide.md` and `~/work/alt-ai/docs/phase-1/evidence/README.md`. Capability evidence is specific to each connector, model and operation. A CLI running on the Mac can still send data to a remote service.

### Local compatibility result

The usual loopback ports 8186 and 11434 did not respond. A disposable, cloud-disabled instance of the installed Ollama binary used a temporary home, a copy of the local Qwen manifest and links to its existing blobs. Only version, model listing and model details were requested. The instance was stopped and its temporary profile discarded. No model was downloaded and no image or chat request was submitted.

| Check in `verify_jpeg` | Required by both checkouts | Observed |
|---|---|---|
| Server version | `0.40.3` | Match |
| Model tag | `qwen3.6:35b-a3b` | Match |
| Local model capabilities | Includes vision | Match |
| [Model digest](https://docs.ollama.com/api/tags) | `0ce5ff81f9ffdf89dd8192ca7b5d34cefd8996a875b3aaaaafaf5c4813569eba` | `ea74e05c0c271485864cebc537b70e9af425b60ad29603063c46f81fec29a318` |

**Consequence.** The installed default bundle fails the digest comparison. The inspected connector would return `CapabilityUnverified` before JPEG inference. This conclusion follows from the observed API response and the source check. It is not a live caption test. The earlier successful synthetic checks in `~/work/alt-ai/docs/phase-1/milestone-10-bu-ollama-migration-overview.md` used the other digest.

**Options for P1-M2.** Locate the previously qualified bundle, or qualify the installed bundle with synthetic JPEGs and review the connector change upstream. Keep the digest check intact. Until qualified, metadata import can be evaluated independently. Report captioning as unavailable and leave derived claims pending. Do not silently switch to a cloud provider.

For a later qualification, include a known shape and count, a text-heavy sign, a blurry scene, an empty background, cancellation and malformed output. Record unsupported objects, valid replies, timeouts and warm versus cold latency. A completed reply still needs evidence checks because [vision models can invent objects](https://arxiv.org/abs/2305.10355). Nothing in the inspected JPEG contract returns an image embedding.

## R7. Qt integration on the current Mac

| Read-only check | Observation |
|---|---|
| OS and hardware | macOS 27.2.1, arm64, Apple M5 Max, 128 GiB unified memory |
| Rust | `rustc --version` and `cargo --version` both reported 1.98.0 |
| Qt | `/opt/homebrew/bin/qmake -v` reported Qt 6.11.2. QtQml, QtQuick and QtWebEngineQuick frameworks were present. |
| Developer tools | `xcode-select -p` pointed to the Xcode developer directory. |

The [owner's CXX-Qt study](https://github.com/pastry-personal5/ai-anki-deck-creator/blob/main/docs/research/cxx-qt.md) (Git blob `40fbd034ffea`) used the same Rust and Qt versions. Its offscreen test exercised QML cell edits, row changes and timers with a disposable model. It left the real Rust bridge, worker, native dialogs, input-method composition and focus changes untested. Those limits matter for editing descriptions and reviewing triples.

| Concern | Evidence and implication |
|---|---|
| Build | The study and `~/work/bu/{Cargo.toml,build.rs}` both use Cargo with CXX-Qt 0.10. `bu` pins 0.10.0 and lists QML resources, bridge files and Qt modules in [CxxQtBuilder](https://docs.rs/cxx-qt-build/0.10.0/cxx_qt_build/struct.CxxQtBuilder.html). Its WebEngine setup in `src/main.rs` and `src/webengine.rs` precedes the application object. A system-browser OAuth flow does not require embedding WebEngine. |
| Review UI | QML fits the existing bridge pattern. A Rust item model can expose a photo, claim, source and review state to a [TableView](https://doc.qt.io/qt-6/qml-qtquick-tableview.html). Editable roles require item flags, a write path and explicit commit handling. Widgets offers conventional desktop editors with additional C++ view wiring. Neither frontend choice is settled here. |
| Worker results | `bu/src/controller.rs` obtains a thread handle. `bu/src/qt_slideshow.rs` queues completions. [CXX-Qt](https://docs.rs/cxx-qt/latest/cxx_qt/struct.CxxQtThread.html) delivers closures to the object's thread. [Qt item models](https://doc.qt.io/qt-6/qabstractitemmodel.html) must be updated there. Keep image decoding, inference, similarity and database work off the GUI thread. |
| Cancellation | Correlate results with the import run, photo and revision. Drop stale results and handle a destroyed receiver. If the owner edits P17 while inference runs, an old result must not replace the edit. A queued UI callback alone cannot guarantee this. Check the revision at write time too. |

**Unverified here.** No app was built. A useful later integration check would show a real Rust-backed row, keep navigation responsive during a worker job, commit a multilingual correction, then cancel or close the view with a result pending. Confirm that no stale write or callback changes the corrected photo.
