#!/bin/bash
# Smoke test of the account panels on a phone over USB: one "ok <name>" or "GAGAL <name>: <why>" per check.
# Needs: one phone in `adb devices` with RJ Tools (debug build) open, node, and this repository.
cd "$(dirname "$0")/../.."
fail=0
ok() { echo "ok $1"; }
bad() { echo "GAGAL $1: $2"; fail=1; }
app() { node tests/hp/cdp.mjs 9333 "const invoke = window.__TAURI_INTERNALS__.invoke; $1"; }
panel() { node tests/hp/cdp.mjs 9333 "$1" "$2"; }

[ "$(adb devices | grep -c 'device$')" = 1 ] || { echo "GAGAL siap: hubungkan tepat satu HP"; exit 1; }
pid=$(adb shell pidof local.rjtools.app | tr -d '\r')
[ -n "$pid" ] || { echo "GAGAL siap: buka RJ Tools di HP"; exit 1; }
adb forward tcp:9333 "localabstract:webview_devtools_remote_$pid" > /dev/null
adb reverse tcp:8791 tcp:8791 > /dev/null
curl -s -o /dev/null http://127.0.0.1:8791/app.html || { node tests/server.js 8791 > /dev/null 2>&1 & sleep 1; }

# An account on the local test platform, made once.
id=$(app "const s = await invoke('get_state'); const a = s.accounts.find(a => a.label === 'Panel uji');
  return a ? a.id : await invoke('add_account', { site: 'uji-lokal', label: 'Panel uji', address: '', domains: '' });" | tr -d '"')
show() { app "await invoke('place_panels', { places: { '$id': { x: 0, y: 120, w: 360, h: 480, clip: null } } }); return 1" > /dev/null; sleep 3; }

# buka: placing the account opens its panel on the test page.
show
live=$(app "const s = await invoke('get_state'); return s.accounts.find(a => a.id === '$id').live")
pages=$(node tests/hp/cdp.mjs 9333 list)
[ "$live" = true ] && [[ "$pages" == *"127.0.0.1:8791/app.html"* ]] && ok buka || bad buka "live=$live pages=$pages"

# blokir: links to other apps, files and the app's own page do nothing but tell the user.
panel "location.href = '/hp-links.html'; return 1" "127.0.0.1:8791" > /dev/null; sleep 2
before=$(app "return (await invoke('get_state')).notices.length")
for link in intent tel file app; do panel "document.getElementById('$link').click(); return 1" "hp-links" > /dev/null; sleep 1; done
where=$(panel "return location.pathname" "hp-links")
notes=$(app "return (await invoke('get_state')).notices.filter(n => n.includes('diblokir')).length")
[ "$where" = '"/hp-links.html"' ] && [ "$notes" -ge 1 ] && ok blokir || bad blokir "where=$where notices=$notes (before $before)"

# popup: window.open opens and loads nothing; the address becomes the panel's popup offer.
panel "document.getElementById('popup').click(); return 1" "hp-links" > /dev/null; sleep 2
offer=$(app "const s = await invoke('get_state'); return s.accounts.find(a => a.id === '$id').popup")
# A hidden probe may still exist for a moment, but it got an empty answer instead of the page.
loaded=$(panel "return document.title + '|' + document.documentElement.outerHTML.length" "?popup")
[ "$offer" = '"http://127.0.0.1:8791"' ] && [[ "$loaded" != *"RJ"* && "$loaded" != *"Uji"* ]] && ok popup || bad popup "offer=$offer loaded=$loaded"
app "return await invoke('panel_action', { id: '$id', action: 'dismiss-popup' })" > /dev/null

# unduh: downloads land in Download/RJ Tools under a cleaned, free name; a blob gets a notice and no file.
dl="/sdcard/Download/RJ Tools"
MSYS_NO_PATHCONV=1 adb shell "rm -f '$dl'/uji-hp*.txt '$dl'/uji-naik*.txt '$dl'/uji-blob*.txt '$dl'/uji-pindah*.txt /sdcard/Download/uji-naik.txt"
panel "document.cookie = 'rahasia=1'; return 1" "hp-links" > /dev/null
for link in unduh unduh naik pindah blob; do panel "document.getElementById('$link').click(); return 1" "hp-links" > /dev/null; sleep 1; done
sleep 4
files=$(MSYS_NO_PATHCONV=1 adb shell "ls '$dl'" | tr -d '\r' | tr '\n' '|')
outside=$(MSYS_NO_PATHCONV=1 adb shell "ls /sdcard/Download/uji-naik.txt 2>/dev/null")
done=$(app "return (await invoke('get_state')).downloads.filter(d => d.file.includes('uji-') && d.status === 'done').length")
blob=$(app "return (await invoke('get_state')).notices.filter(n => n.includes('belum bisa disimpan di Android')).length")
[[ "|$files" == *"|uji-hp.txt|"* && "|$files" == *"|uji-hp (2).txt|"* && "$files" == *"uji-naik.txt"* && "$files" != *"uji-blob"* ]] \
  && [ -z "$outside" ] && [ "$done" -ge 3 ] && [ "$blob" -ge 1 ] && ok unduh || bad unduh "files=$files outside=$outside done=$done blob=$blob"

# pindah: a download sent to another site by a redirect arrives there without this site's cookies.
leak=$(curl -s "http://127.0.0.1:8791/cookie-lampiran?n=uji-pindah.txt")
[[ "$files" == *"uji-pindah.txt"* ]] && [ -z "$leak" ] && ok pindah || bad pindah "cookie=$leak files=$files"

# data: a table on the panel's page is kept and read the same as on the PC (tests/e2e/data.mjs).
panel "location.href = '/hp-tabel.html'; return 1" "hp-links" > /dev/null; sleep 3
table=$(app "for (const t of (await invoke('get_state')).tables.filter(t => t.name === 'Tabel HP')) await invoke('delete_table', { id: t.id });
  const rows = await invoke('add_table', { name: 'Tabel HP', account: '$id', index: 1 });
  const t = (await invoke('get_state')).tables.find(t => t.name === 'Tabel HP');
  const got = JSON.stringify([rows, await invoke('get_table', { id: t.id })]); await invoke('delete_table', { id: t.id }); return got" 2>&1)
[ "$table" = '"[2,[[\"Produk\",\"Harga\"],[\"Kopi, susu\",\"=1+1\"]]]"' ] && ok data || bad data "table=$table"

# bahan: a file path the app does not own is refused with a pointer to Impor.
material=$(app "try { await invoke('add_material', { name: 'uji', kind: 'file', value: '/sdcard/Download/a.png' }); return 'diterima' } catch (e) { return String(e) }")
[[ "$material" == *"Pakai Impor"* ]] && ok bahan || bad bahan "$material"

# layar: Tampilkan on the account's row opens the panel screen (HP 02) without the bottom bar; Back closes it.
app "document.querySelector('#accounts li[data-account=\"$id\"] .sitem').click(); await new Promise(r => setTimeout(r, 700));
  document.querySelector('[data-do=\"show\"][data-id=\"$id\"]').click(); return 1" > /dev/null; sleep 3
opened=$(app "const nav = document.querySelector('.botnav'); const s = await invoke('get_state');
  return [!!document.getElementById('hp-panel'), getComputedStyle(nav).display, s.accounts.find(a => a.id === '$id').live].join()")
# putar: when the window changes size (turning the phone, the keyboard) the panel follows the screen's box.
size() { app "const b = document.querySelector('#hp-panel .body'); b.style.flex = '$1'; b.style.height = '$2';
  window.dispatchEvent(new Event('resize')); return 1" > /dev/null; sleep 2; }
size none 200px; small=$(panel "return innerHeight" "hp-tabel"); size '' ''
app "history.back(); return 1" > /dev/null; sleep 2
closed=$(app "return [!!document.getElementById('hp-panel'), getComputedStyle(document.querySelector('.botnav')).display].join()")
[ "$opened" = '"true,none,true"' ] && [ "$closed" = '"false,flex"' ] && ok layar || bad layar "opened=$opened closed=$closed"
[ "${small:-0}" -ge 190 ] && [ "${small:-0}" -le 210 ] && ok putar || bad putar "innerHeight=$small (200 diharapkan)"

# parkir: a panel off the screen is hidden, so its page all but stops drawing (shown, it gets 60+ frames a second).
# The page's visibilityState stays "visible" either way, so the frames are what is counted.
parked=$(panel "let n = 0; const tick = () => { n++; requestAnimationFrame(tick); }; requestAnimationFrame(tick);
  await new Promise(r => setTimeout(r, 1000)); return n" "hp-tabel")
[ "${parked:-99}" -lt 30 ] && ok parkir || bad parkir "frames=$parked per second"

# latar: after the home screen and back, the panel is still live.
adb shell input keyevent KEYCODE_HOME; sleep 2
adb shell am start -n local.rjtools.app/.MainActivity > /dev/null; sleep 2
live=$(app "const s = await invoke('get_state'); return s.accounts.find(a => a.id === '$id').live")
[ "$live" = true ] && ok latar || bad latar "live=$live"

# keluar: logout deletes the panel's cookies; the next panel starts without them.
panel "document.cookie = 'uji=1; max-age=3600'; return document.cookie" "127.0.0.1:8791" > /dev/null
app "return await invoke('logout_account', { id: '$id' })" > /dev/null
show
cookie=$(panel "return document.cookie" "127.0.0.1:8791")
[[ "$cookie" != *"uji=1"* ]] && ok keluar || bad keluar "cookie=$cookie"

# hapus: deleting an account whose panel is open does not crash the app.
del=$(app "return await invoke('add_account', { site: 'uji-lokal', label: 'Hapus uji', address: '', domains: '' })" | tr -d '"')
app "await invoke('place_panels', { places: { '$del': { x: 0, y: 120, w: 360, h: 480, clip: null } } }); return 1" > /dev/null; sleep 2
app "return await invoke('delete_account', { id: '$del' })" > /dev/null
[ -n "$(adb shell pidof local.rjtools.app | tr -d '\r')" ] && ok hapus || bad hapus "aplikasi berhenti"

# platform: a platform is saved and deleted again (stage 1, kept working).
site=$(app "const records = { loginDomains: '', termsUrl: '', checkedOn: '', uploadFolders: '', agentMax: '' };
  const id = await invoke('save_site', { id: null, name: 'Platform HP uji', address: 'http://127.0.0.1:8791/', domains: '', records });
  const saved = (await invoke('get_state')).sites.some(s => s.id === id); await invoke('delete_site', { id });
  return [saved, (await invoke('get_state')).sites.some(s => s.id === id)].join()")
[ "$site" = '"true,false"' ] && ok platform || bad platform "$site"

# sisa: profiles the WebView still held are deleted when the app starts again.
app "await invoke('place_panels', { places: {} }); return 1" > /dev/null
adb shell am force-stop local.rjtools.app; adb shell am start -n local.rjtools.app/.MainActivity > /dev/null; sleep 5
pid=$(adb shell pidof local.rjtools.app | tr -d '\r'); adb forward tcp:9333 "localabstract:webview_devtools_remote_$pid" > /dev/null
pending=$(app "return (await invoke('get_state')).pendingDeletion")
[ "$pending" = 0 ] && ok sisa || bad sisa "pending=$pending"
exit $fail
