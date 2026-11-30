"""Check interruption recovery without replacing unrelated data."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('prepare_data', ROOT / 'tools/prepare-data.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class PrepareDataTest(unittest.TestCase):
    def test_copy_and_hardlink_recovery(self):
        (ROOT / '.work').mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / '.work') as folder:
            base = Path(folder)
            source = base / 'input'
            for directory in ('system', 'script', 'font', 'psvita', 'savedata'):
                (source / directory).mkdir(parents=True)
            for name in ('system.ini', 'system/first.iet', 'system/csv_vita.tbl', 'script/main.ast'):
                (source / name).write_text(name, encoding='utf-8')
            (source / 'savedata/private.dat').write_text('private', encoding='utf-8')
            output = base / 'linked'
            module.prepare(source, output, 'hardlink')
            module.prepare(source, output, 'hardlink', resume=True)
            self.assertFalse((output / 'game/savedata').exists())
            self.assertTrue((source / 'system.ini').samefile(output / 'game/system.ini'))
            with self.assertRaises(FileExistsError):
                module.prepare(source, output, 'hardlink')
            # Simulate an unrelated file placed in a partially prepared directory.
            victim = output / 'game/system.ini'
            victim.unlink()
            victim.write_text('keep this', encoding='utf-8')
            with self.assertRaises(FileExistsError):
                module.prepare(source, output, 'hardlink', resume=True)
            self.assertEqual(victim.read_text(), 'keep this')
            self.assertEqual((source / 'system.ini').read_text(), 'system.ini')
            with self.assertRaises(ValueError):
                module.prepare(source, source / 'nested', 'copy')
            copied = base / 'copy'
            module.prepare(source, copied, 'copy')
            self.assertEqual((copied / 'game/system.ini').read_bytes(), (source / 'system.ini').read_bytes())
            self.assertFalse((copied / 'game/system.ini').samefile(source / 'system.ini'))

if __name__ == '__main__':
    unittest.main()
