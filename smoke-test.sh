#!/usr/bin/env bash
# inkflow Rust core — end-to-end smoke test.
# Builds the release binary and checks EVERY function with real files
# in a scratch dir under $HOME (NOT /tmp: the VM's /tmp is a small tmpfs
# and may be full). Prints PASS/FAIL per check and a final count;
# exits non-zero on any failure.
set -u
cd "$(dirname "$0")/rust" || exit 1
RUST_DIR="$(pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

PASS=0
FAIL=0
check() { # check "name" <command...>
  local name="$1"; shift
  if "$@" >"$WORK/last.log" 2>&1; then
    PASS=$((PASS+1)); echo "PASS: $name"
  else
    FAIL=$((FAIL+1)); echo "FAIL: $name"
    sed 's/^/      /' "$WORK/last.log" | head -20
  fi
}
check_output_contains() { # check_output_contains "name" "needle" <command...>
  local name="$1" needle="$2"; shift 2
  if "$@" >"$WORK/last.log" 2>&1 && grep -qF "$needle" "$WORK/last.log"; then
    PASS=$((PASS+1)); echo "PASS: $name"
  else
    FAIL=$((FAIL+1)); echo "FAIL: $name (expected '$needle' in output)"
    sed 's/^/      /' "$WORK/last.log" | head -20
  fi
}

WORK="$(mktemp -d "$HOME/.inkflow-smoke-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

echo "== build =="
check "cargo build --release" cargo build --release
BIN="$RUST_DIR/target/release/inkflow"
[ -x "$BIN" ] || { echo "FAIL: binary missing at $BIN"; exit 1; }
echo "binary: $(ls -la "$BIN" | awk '{print $5}') bytes"

mkdir -p "$WORK/files"
cd "$WORK/files" || exit 1

echo "== hardware =="
check_output_contains "hardware --json parses" '"tier"' "$BIN" hardware --json
"$BIN" hardware --json > hw.json
check "hardware tier is known" python3 -c "
import json,sys
v=json.load(open('hw.json'))
assert v['tier'] in ('CloudOnly','Light','Pro'), v['tier']
assert v['total_ram_gb']>0 and v['cpu_cores']>=1
assert 'allowed_models' in v and 'blocked_models' in v
for f in v['llama_flags']:
    assert '-ctk q8_0' in f and '-ctv q8_0' in f and '--mmap' in f, f
print('tier', v['tier'], 'ram', v['total_ram_gb'], 'GB, cores', v['cpu_cores'])
"
check_output_contains "hardware human output" 'Tier:' "$BIN" hardware

echo "== handwriting =="
check_output_contains "handwrite lined + warning printed" "Diqqat! Bu tasvir" \
  "$BIN" handwrite --text "The mitochondria is the powerhouse of the cell. Cells need energy to function." --out note-lined.png --style lined --pen blue
check "handwrite PNG is valid + warning in tEXt metadata" python3 -c "
import struct,sys
d=open('note-lined.png','rb').read()
assert d[:8]==b'\x89PNG\r\n\x1a\n', 'bad PNG magic'
i=8; found=False
while i+8<=len(d):
    ln=struct.unpack('>I',d[i:i+4])[0]; ty=d[i+4:i+8]
    if ty==b'tEXt':
        kw,_,txt=d[i+8:i+8+ln].partition(b'\x00')
        if kw==b'Warning' and b'Telegram/LMS' in txt: found=True
    if ty==b'IEND': break
    i+=12+ln
assert found, 'Warning tEXt chunk missing'
print('PNG ok,', len(d), 'bytes, warning metadata present')
"
"$BIN" handwrite --text "The mitochondria is the powerhouse of the cell." --out note2.png --seed 42
"$BIN" handwrite --text "The mitochondria is the powerhouse of the cell." --out note3.png --seed 42
check "handwrite deterministic (same seed = same bytes)" cmp note2.png note3.png
check_output_contains "handwrite grid style" "Diqqat!" \
  "$BIN" handwrite --text "Grid test 123." --out note-grid.png --style grid --pen black
check_output_contains "handwrite plain style" "Diqqat!" \
  "$BIN" handwrite --text "Plain test." --out note-plain.png --style plain

echo "== handwriting v0.2.0: 10 styles + scripts =="
for i in 1 2 3 4 5 6 7 8 9 10; do
  check_output_contains "handwrite style $i" "Diqqat!" \
    "$BIN" handwrite --text "Salom dunyo! The quick brown fox 123." --out "style-$i.png" --style lined --font-style "$i"
done
check "styles 1 and 7 differ" bash -c "! cmp -s style-1.png style-7.png"
check_output_contains "handwrite random style" "Diqqat!" \
  "$BIN" handwrite --text "Tasodifiy uslub." --out style-random.png --style lined --font-style random --seed 7
check_output_contains "handwrite math grid (5mm)" "Diqqat!" \
  "$BIN" handwrite --text "Katakli daftar: x + y = 5." --out note-mathgrid.png --style grid --pen black
check_output_contains "handwrite clean white" "Diqqat!" \
  "$BIN" handwrite --text "Printer uchun toza varoq." --out note-clean.png --style lined --clean-white
# Language samples: Uzbek (Latin + Cyrillic), Russian, Kazakh, Arabic RTL,
# Hindi, Korean, Japanese.
check_output_contains "handwrite Uzbek Latin (o'/g')" "Diqqat!" \
  "$BIN" handwrite --text "Assalomu alaykum! O‘zbek tili g‘alaba qozonadi." --out lang-uz-lat.png --font-style random --seed 1
check_output_contains "handwrite Uzbek Cyrillic" "Diqqat!" \
  "$BIN" handwrite --text "Ассалому алайкум! Ўзбек тили." --out lang-uz-cyr.png --font-style random --seed 2
check_output_contains "handwrite Russian" "Diqqat!" \
  "$BIN" handwrite --text "Привет, мир! Это тестовая запись." --out lang-ru.png --font-style 7
check_output_contains "handwrite Kazakh" "Diqqat!" \
  "$BIN" handwrite --text "Сәлем, әлем! Қазақ тілі: ә, ғ, қ, ң, ө, ұ, ү, һ, і." --out lang-kz.png --font-style 7
check_output_contains "handwrite Arabic RTL" "Diqqat!" \
  "$BIN" handwrite --text "السلام عليكم، هذا اختبار للخط العربي." --out lang-ar.png --font-style random --seed 3
check_output_contains "handwrite Hindi" "Diqqat!" \
  "$BIN" handwrite --text "नमस्ते दुनिया, यह हिंदी में एक परीक्षण है।" --out lang-hi.png --font-style 3
check_output_contains "handwrite Korean" "Diqqat!" \
  "$BIN" handwrite --text "안녕하세요, 이것은 한국어 테스트입니다." --out lang-ko.png --font-style 5
check_output_contains "handwrite Japanese" "Diqqat!" \
  "$BIN" handwrite --text "こんにちは、これは日本語のテストです。漢字も書けます。" --out lang-ja.png --font-style 9
check "language/style PNGs are valid + non-empty" python3 -c "
import glob
for f in sorted(glob.glob('lang-*.png')) + ['style-random.png', 'note-mathgrid.png', 'note-clean.png']:
    d = open(f, 'rb').read()
    assert d[:8] == b'\x89PNG\r\n\x1a\n', f
    assert len(d) > 5000, (f, len(d))
print('all language/style PNGs valid')
"
# Font-sample fallback: 3 glyphs only -> note printed, render still works.
mkdir -p sample
python3 -c "
import zlib,struct
def png(path,w,h,ink):
    def chunk(t,data):
        c=t+data; return struct.pack('>I',len(data))+c+struct.pack('>I',zlib.crc32(c)&0xffffffff)
    raw=b''.join(b'\x00'+bytes([0 if (x,y) in ink else 255 for x in range(w)]) for y in range(h))
    open(path,'wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,0,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))
ink={(x,y) for x in range(10,25) for y in range(10,30)}
for ch in 'abc': png('sample/%s.png'%ch,40,40,ink)
"
check_output_contains "handwrite font-sample fallback note" "only 3 glyphs" \
  "$BIN" handwrite --text "abc test" --out note-sample.png --font-sample sample

echo "== pdf =="
# 20 solid pages (python stdlib PNG writer) for the exact 14..18 spec range.
python3 -c "
import zlib,struct
def png(path,w,h,rgb):
    def chunk(t,data):
        c=t+data; return struct.pack('>I',len(data))+c+struct.pack('>I',zlib.crc32(c)&0xffffffff)
    row=b'\x00'+bytes(rgb)*w
    raw=row*h
    open(path,'wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))
for i in range(20): png('page%02d.png'%i,200,300,(240,240,245))
"
PAGES=$(for i in $(seq 0 19); do printf "page%02d.png," "$i"; done | sed 's/,$//')
check "pdf-from-images 20 pages" "$BIN" pdf-from-images --inputs "$PAGES" --out book.pdf
pdf_pages() { # pdf_pages file -> page count (probe with pdf-split)
  local f="$1" n=1
  while "$BIN" pdf-split --input "$f" --pages "1..$n" --out "$WORK/probe.pdf" >/dev/null 2>&1; do n=$((n+1)); done
  echo $((n-1))
}
check "pdf-from-images has 20 pages" test "$(pdf_pages book.pdf)" = "20"
check "pdf-split 14..18" "$BIN" pdf-split --input book.pdf --pages 14..18 --out split.pdf
check "pdf-split 14..18 has 5 pages" test "$(pdf_pages split.pdf)" = "5"
"$BIN" pdf-split --input book.pdf --pages 14-18 --out split-dash.pdf
"$BIN" pdf-split --input book.pdf --pages 14,15,16,17,18 --out split-list.pdf
check "pdf-split 14-18 == 14..18 bytes" cmp split.pdf split-dash.pdf
check "pdf-split 14,15,16,17,18 == 14..18 bytes" cmp split.pdf split-list.pdf
check "pdf-split out-of-range fails cleanly" bash -c "$BIN pdf-split --input book.pdf --pages 21..25 --out bad.pdf 2>&1 | grep -q 'out of range'"
check "pdf-merge 20+5=25 pages" "$BIN" pdf-merge --inputs book.pdf,split.pdf --out merged.pdf
check "merged pdf has 25 pages" test "$(pdf_pages merged.pdf)" = "25"
BEFORE=$(stat -c%s book.pdf)
check "pdf-compress" "$BIN" pdf-compress --input book.pdf --out comp.pdf
AFTER=$(stat -c%s comp.pdf)
check "pdf-compress smaller-or-equal ($AFTER <= $BEFORE)" test "$AFTER" -le "$BEFORE"
check "compressed pdf still valid (20 pages)" test "$(pdf_pages comp.pdf)" = "20"
# Real notebook images into a PDF.
check "pdf-from-images with handwriting PNGs" "$BIN" pdf-from-images --inputs note-lined.png,note-grid.png --out notes.pdf
check "notes pdf has 2 pages" test "$(pdf_pages notes.pdf)" = "2"

echo "== scan =="
check_output_contains "scan deskews + binarizes" "Scanned" \
  "$BIN" scan --input note-lined.png --out scanned.png
check "scan output is grayscale PNG (IHDR color type 0)" python3 -c "
import struct
d=open('scanned.png','rb').read()
assert d[:8]==b'\x89PNG\r\n\x1a\n'
ln=struct.unpack('>I',d[8:12])[0]; assert d[12:16]==b'IHDR'
w,h,bd,ct=struct.unpack('>IIBB',d[16:26])
assert ct==0, 'color type %d, expected 0 (grayscale)'%ct
print('grayscale', w, 'x', h)
"

echo "== docx / pptx =="
check "docx builds" "$BIN" docx --title "Fotosintez" --author "Test Talaba" \
  --sections "Kirish:Fotosintez haqida kirish matni.;Xulosa:Xulosa matni." --out referat.docx
check "docx is valid OOXML (zip + TOC + PAGE footer)" python3 -c "
import zipfile,xml.etree.ElementTree as ET
z=zipfile.ZipFile('referat.docx')
names=z.namelist()
assert '[Content_Types].xml' in names and 'word/document.xml' in names and 'word/footer1.xml' in names, names
doc=ET.fromstring(z.read('word/document.xml'))
assert 'Fotosintez' in z.read('word/document.xml').decode()
assert 'TOC' in z.read('word/document.xml').decode()
assert 'PAGE' in z.read('word/footer1.xml').decode()
print('docx ok:', names)
"
check "pptx builds" "$BIN" pptx --title "Fotosintez taqdimoti" \
  --slides "Kirish|Birinchi nuqta;Xulosa|Yakuniy nuqta" --out taqdimot.pptx
check "pptx is valid OOXML (zip + 3 slides + #1D4ED8 accent)" python3 -c "
import zipfile,xml.etree.ElementTree as ET
z=zipfile.ZipFile('taqdimot.pptx')
names=z.namelist()
for n in ['[Content_Types].xml','ppt/slides/slide1.xml','ppt/slides/slide2.xml','ppt/slides/slide3.xml','ppt/theme/theme1.xml']:
    assert n in names, n
    ET.fromstring(z.read(n))  # well-formed XML
s2=z.read('ppt/slides/slide2.xml').decode()
assert 'Kirish' in s2 and '1D4ED8' in s2
assert '8B5CF6' not in s2, 'no purple allowed'
assert '1D4ED8' in z.read('ppt/theme/theme1.xml').decode()
print('pptx ok:', len(names), 'parts')
"

echo "== quiz =="
cat > pages.txt <<'EOF'
Photosynthesis is the process by which plants convert sunlight into chemical energy. Photosynthesis takes place in the chloroplast of plant cells. Chlorophyll is the green pigment that captures sunlight during photosynthesis. The process of photosynthesis releases oxygen as a byproduct. Plants use the chemical energy from photosynthesis to grow and produce glucose. Glucose is stored by plants as starch for later use. The chloroplast contains chlorophyll and the enzymes needed for photosynthesis.
EOF
check "quiz builds 5 questions" "$BIN" quiz --text pages.txt --count 5 --out quiz.json
check "quiz JSON has 5 grounded questions" python3 -c "
import json
q=json.load(open('quiz.json'))
assert q['grounded'] is True
assert len(q['questions'])==5, len(q['questions'])
src=open('pages.txt').read()
for item in q['questions']:
    assert '______' in item['question']
    assert item['answer'] in src, item
    assert item['source_sentence'] in src, item
print('quiz ok: 5/5 grounded')
"

echo "== agent =="
check "agent verbatim runs" "$BIN" agent --mode verbatim --pages-text pages.txt \
  --prompt "write it in my notebook and make a quiz" --out-dir agent-verbatim --count 3
check "agent verbatim report: mode + no fallback + artifacts" python3 -c "
import json,os
# agent prints JSON to stdout; re-run capturing it
import subprocess
r=subprocess.run(['$BIN','agent','--mode','verbatim','--pages-text','pages.txt','--prompt','write it in my notebook and make a quiz','--out-dir','agent-verbatim','--count','3'],capture_output=True,text=True)
rep=json.loads(r.stdout)
assert rep['mode']=='verbatim' and rep['fallback_used'] is False, rep
assert 'render_handwriting' in rep['plan'] and 'generate_quiz' in rep['plan']
assert os.path.exists('agent-verbatim/handwriting.png')
assert os.path.exists('agent-verbatim/quiz.json')
print('verbatim ok:', rep['plan'])
"
check "agent grounded (offline) falls back honestly" "$BIN" agent --mode grounded --pages-text pages.txt \
  --prompt "summarize and build a docx and pptx" --local-url http://127.0.0.1:1 --out-dir agent-grounded
check "agent grounded report: fallback + extractive summary + artifacts" python3 -c "
import json,os,subprocess
r=subprocess.run(['$BIN','agent','--mode','grounded','--pages-text','pages.txt','--prompt','summarize and build a docx and pptx','--local-url','http://127.0.0.1:1','--out-dir','agent-grounded'],capture_output=True,text=True)
rep=json.loads(r.stdout)
assert rep['mode']=='grounded' and rep['fallback_used'] is True, rep
assert 'Extractive summary' in rep['fallback_note'], rep['fallback_note']
src=open('pages.txt').read()
for s in rep['summary'].split('. '):
    s=s.strip().rstrip('.')
    if s: assert s in src, 'summary sentence not from source: '+s
assert os.path.exists('agent-grounded/document.docx')
assert os.path.exists('agent-grounded/presentation.pptx')
print('grounded fallback ok:', rep['plan'])
"
check "agent compress_pdf tool with --pdf" "$BIN" agent --mode verbatim --pages-text pages.txt \
  --prompt "compress the pdf please" --pdf book.pdf --out-dir agent-compress
check "agent compress artifact exists" test -f agent-compress/compressed.pdf

echo
echo "=================================="
echo "smoke-test: $PASS passed, $FAIL failed"
echo "=================================="
[ "$FAIL" -eq 0 ]
