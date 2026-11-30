"""Prepare local game data separately from the VPK; never include saves/caches."""
import argparse
import json
import os
from pathlib import Path
import shutil

def prepare(source, destination, mode, resume=False):
    source = source.resolve(strict=True)
    destination = destination.resolve()
    if destination == source or source in destination.parents:
        raise ValueError('Output must be outside input')
    if resume and mode != 'hardlink':
        raise ValueError('Resume is only supported for verified hardlinks')
    if destination.exists() and not resume:
        raise FileExistsError(f'Refusing to overwrite {destination}')
    required = ('system.ini', 'system/first.iet', 'system/csv_vita.tbl')
    for name in required:
        if not (source / name).is_file():
            raise FileNotFoundError(source / name)
    for name in ('system', 'script', 'font', 'psvita'):
        if not (source / name).is_dir():
            raise FileNotFoundError(source / name)
    count = size = 0
    destination.mkdir(parents=True, exist_ok=resume)
    manifest = []
    for item in ('system.ini', 'system', 'script', 'font', 'psvita'):
        base = source / item
        files = [base] if base.is_file() else sorted(base.rglob('*'))
        for file in files:
            if not file.is_file():
                continue
            relative = file.relative_to(source)
            out = destination / 'game' / relative
            out.parent.mkdir(parents=True, exist_ok=True)
            if out.exists():
                if not resume or not os.path.samefile(file, out):
                    raise FileExistsError(f'Refusing to replace unrelated file: {out}')
            elif mode == 'hardlink':
                os.link(file.resolve(), out)
            else:
                shutil.copy2(file, out)
            length = file.stat().st_size
            if out.stat().st_size != length:
                raise IOError(f'Copy size mismatch: {relative}')
            manifest.append({'path': 'game/' + relative.as_posix(), 'bytes': length})
            count += 1
            size += length
            if count % 10000 == 0:
                print(f'Prepared {count} files...', flush=True)
    expected = {row['path'] for row in manifest} | {'data-manifest.json'}
    extra = {p.relative_to(destination).as_posix() for p in destination.rglob('*')
             if p.is_file()} - expected
    if extra:
        raise ValueError(f'Unexpected output files: {sorted(extra)[:5]}')
    record = {'files': count, 'bytes': size, 'mode': mode, 'entries': manifest}
    (destination / 'data-manifest.json').write_text(json.dumps(record, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(f'Prepared {count} files, {size} bytes at {destination} ({mode})')

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, required=True, help='Existing game/ folder')
    parser.add_argument('--output', type=Path, default=Path(__file__).resolve().parents[1] / 'dist/summerpocketsRB')
    parser.add_argument('--mode', choices=('copy', 'hardlink'), default='copy')
    parser.add_argument('--resume', action='store_true', help='Resume only existing hardlinks to the same input files')
    args = parser.parse_args()
    prepare(args.source, args.output, args.mode, args.resume)
