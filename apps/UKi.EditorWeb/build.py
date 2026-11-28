"""Build the one-file browser editor: editor.html with the engine (uki.wasm), the pack (gzipped) and the render worker
baked in, so it opens straight from disk (file://), no server and no exe.

    cargo build --release -p uki-ffi --target wasm32-unknown-unknown      (in uki/)
    python -I apps/UKi.EditorWeb/build.py [pack.ukpack] [out.html]

Default out: "UKi Editor/HTML/UKi Editor.html" (git-ignored: it holds the pack). A newer UKi = rebuild with the new
uki.wasm / pack; the page reads its controls and menu from the pack."""
import base64, gzip, json, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
pack = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, '_work', 'kklrec_v8', 'kkl.ukpack')
out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, 'UKi Editor', 'HTML', 'UKi Editor.html')
wasm = os.path.join(ROOT, 'uki', 'target', 'wasm32-unknown-unknown', 'release', 'uki.wasm')

w = base64.b64encode(open(wasm, 'rb').read()).decode()
raw = open(pack, 'rb').read()
p = base64.b64encode(raw if raw[:2] == bytes([0x1F, 0x8B]) else gzip.compress(raw, 9)).decode()  # packs come gzipped
worker = open(os.path.join(ROOT, 'uki', 'bindings', 'js', 'uki.js'), encoding='utf-8').read() + '\n' + \
    open(os.path.join(HERE, 'worker.js'), encoding='utf-8').read()
data = 'window.UKI_WASM_B64=%s;\nwindow.UKI_PACK_B64=%s;\nwindow.UKI_WORKER_SRC=%s;\n' % (json.dumps(w), json.dumps(p), json.dumps(worker))
page = open(os.path.join(HERE, 'editor.html'), encoding='utf-8').read()
assert '/*UKI_DATA*/' in page
# the data is one huge script line: keep any '</script>' inside it from closing the tag
page = page.replace('/*UKI_DATA*/', data.replace('</', '<\\/'))
os.makedirs(os.path.dirname(out), exist_ok=True)
open(out, 'w', encoding='utf-8').write(page)
print('%s (%.1f MB)' % (out, os.path.getsize(out) / 1e6))
