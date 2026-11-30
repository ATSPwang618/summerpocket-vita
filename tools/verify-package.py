"""Verify dedicated identity and exact user bubble assets without rewriting them."""
import hashlib
from pathlib import Path
import struct
import xml.etree.ElementTree as ET
import zipfile

root = Path(__file__).resolve().parents[1]
package = root / 'release/summerpocket-vita.vpk'
art = root / 'resources/sce_sys'
with zipfile.ZipFile(package) as archive:
    sfo = archive.read('sce_sys/param.sfo')
    magic, version, keys, values, count = struct.unpack_from('<5I', sfo)
    assert magic == 0x46535000
    metadata = {}
    for index in range(count):
        key, fmt, length, maximum, offset = struct.unpack_from('<HHIII', sfo, 20 + index * 16)
        name = sfo[keys + key:sfo.index(b'\0', keys + key)].decode()
        raw = sfo[values + offset:values + offset + length]
        metadata[name] = struct.unpack('<I', raw)[0] if fmt == 0x404 else raw.rstrip(b'\0').decode('utf-8')
    for name, expected in {'TITLE_ID': 'POCKE0001', 'TITLE': 'Summer Pockets REFLECTION BLUE',
                           'APP_VER': '00.10', 'ATTRIBUTE2': 12}.items():
        assert metadata[name] == expected, (name, metadata[name])
        print(f'PASS {name}={metadata[name]}')
    checked = 0
    for path in sorted(art.rglob('*')):
        if not path.is_file() or path.name == 'param.sfo':
            continue
        name = 'sce_sys/' + path.relative_to(art).as_posix()
        assert archive.read(name) == path.read_bytes(), name
        print(f'PASS original artwork bytes: {name}')
        checked += 1
    template = ET.fromstring(archive.read('sce_sys/livearea/contents/template.xml'))
    for node in template.iter():
        if node.tag in ('image', 'startup-image') and node.text and node.text.strip():
            assert 'sce_sys/livearea/contents/' + node.text.strip() in archive.namelist()
    assert not any(name.startswith('demos/') for name in archive.namelist())
    assert archive.read('eboot.bin') == (package.parent / 'eboot.bin').read_bytes()
    print(f'PASS {checked} artwork/template files, LiveArea references, eboot, no bundled demo')
print(f'VPK bytes={package.stat().st_size}')
print(f'SHA256={hashlib.sha256(package.read_bytes()).hexdigest()}')
elf = (root / '.work/build/summerpocket_vita').read_bytes()
for forbidden in (b'ux0:data/art3m1s-gxm', b'ux0:/data/art3m1s-gxm', b'SPRB_LOCAL_TEST',
                  b'game-selector', b'library-catalog.bin', b'library-glyphs.bin', b'library-view.txt'):
    assert forbidden not in elf, f'Legacy runtime dependency: {forbidden!r}'
print('PASS linked executable has no legacy data paths, test game ID or selector cache filenames')
