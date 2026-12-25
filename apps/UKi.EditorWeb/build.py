"""Build the one-file browser editor and the asset editor (assets.html -> "UKi Asset Editor....html" next to it): editor.html with the engine (uki.wasm), and the render worker
baked in, so it opens straight from disk (file://), no server and no exe.

    cargo build --release -p uki-ffi --target wasm32-unknown-unknown      (in uki/)
    python -I apps/UKi.EditorWeb/build.py [out.html]                  the pages, no pack in them ("UKi Editor/HTML")
    python -I apps/UKi.EditorWeb/build.py --with-pack [pack] [out]   for the headless checks (_work/editor_test)

A newer UKi = rebuild with the new uki.wasm; the pages read their controls and menu from the pack opened."""
import base64, gzip, json, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
args = sys.argv[1:]
# the pages hold no pack at all (user, 2026-12-21): the base pack and add-ons are opened in them, as every user does.
# --with-pack [pack]: a page with the base pack inside, for the headless checks only (-> _work/editor_test)
with_pack = '--with-pack' in args
args = [a for a in args if a not in ('--with-pack', '--no-pack')]
pack = args.pop(0) if with_pack and args and args[0].endswith('.ukpack') else os.path.join(ROOT, '_work', 'kklrec_v8', 'kkl.ukpack')
out = args[0] if args else os.path.join(ROOT, *(('_work', 'editor_test') if with_pack else ('UKi Editor', 'HTML')), 'UKi Editor.html')
no_pack = not with_pack
wasm = os.path.join(ROOT, 'uki', 'target', 'wasm32-unknown-unknown', 'release', 'uki.wasm')

w = base64.b64encode(open(wasm, 'rb').read()).decode()
raw = b'' if no_pack else open(pack, 'rb').read()
p = '' if no_pack else base64.b64encode(raw if raw[:2] == bytes([0x1F, 0x8B]) else gzip.compress(raw, 9)).decode()  # packs come gzipped
worker = open(os.path.join(ROOT, 'uki', 'bindings', 'js', 'uki.js'), encoding='utf-8').read() + '\n' + \
    open(os.path.join(ROOT, 'uki', 'bindings', 'js', 'uki_webgl.js'), encoding='utf-8').read() + '\n' + \
    open(os.path.join(HERE, 'worker.js'), encoding='utf-8').read()
data = 'window.UKI_WASM_B64=%s;\nwindow.UKI_PACK_B64=%s;\nwindow.UKI_WORKER_SRC=%s;\n' % (json.dumps(w), json.dumps(p), json.dumps(worker))
chara_ui = open(os.path.join(HERE, 'chara_ui.js'), encoding='utf-8').read() + '\n' + \
    open(os.path.join(HERE, 'attach_ui.js'), encoding='utf-8').read()
for src, dst in [('editor.html', out), ('assets.html', os.path.join(os.path.dirname(out), os.path.basename(out).replace('UKi Editor', 'UKi Asset Editor')))]:
    page = open(os.path.join(HERE, src), encoding='utf-8').read()
    assert '/*UKI_DATA*/' in page and '/*CHARA_UI*/' in page, src
    page = page.replace('/*CHARA_UI*/', chara_ui)
    # the data is one huge script line: keep any '</script>' inside it from closing the tag
    page = page.replace('/*UKI_DATA*/', data.replace('</', '<\\/'))
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    open(dst, 'w', encoding='utf-8').write(page)
    print('%s (%.1f MB)' % (dst, os.path.getsize(dst) / 1e6))
    if src == 'assets.html':
        # the asset editor in its own app window (no tabs: Ctrl+Z, Ctrl+S... go to the editor, not the browser)
        bat = dst[:-5] + '.bat'
        name = os.path.basename(dst)
        lines = ['@echo off', 'rem Opens %s as an app window (Edge, which comes with Windows).' % name,
                 'start "" msedge --app="file:///%%~dp0%s" --start-maximized' % name]
        open(bat, 'w', encoding='utf-8').write('\r\n'.join(lines) + '\r\n')
        print(bat)
