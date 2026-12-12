#!/usr/bin/env python3
"""Record Swift dictionary adapters and compare the shipped Rust library.

A staged copy uses the same repository-relative filenames, leaving source files
unchanged. Only generated manifests and cases travel back to the workspace.
"""
import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
RUST = HERE.parents[1]
ROOT = RUST.parent
FIXTURES = HERE / 'ledger'
SOURCE = Path('Easydict/Swift/Service/Dictionary/MDict')
READER = SOURCE / 'MDictReader'
UNITS = {
    'manager': SOURCE / 'MDictManager.swift',
    'digest': READER / 'MDictRIPEMD128.swift',
    'adapter': Path('rust/mdict/verification/Adapter.swift'),
    'log': Path('rust/mdict/verification/Support.swift'),
}


def inputs(unit):
    if unit == 'log':
        for messages in [[], [''], ['missing MDX'], ['词典', '☕ café'], ['a\nb', 'x\ty', '']]:
            yield 'logError', [messages]
    elif unit == 'manager':
        files = ['first.mdx', 'sample.mdx', '词典.mdx']
        for name in [*files, 'sample.mdd', 'sample.001.mdd', 'bad.txt', 'orphan.mdd']:
            yield 'importDictionary', [[], name]
        for name in ['first.mdx', 'sample.001.mdd', 'sample.mdx', '词典.mdx']:
            yield 'importDictionary', [files, name]
        for index in range(len(files)):
            yield 'removeDictionary', [files, index]
            for enabled in (True, False):
                yield 'setEnabled', [files, index, enabled]
            for to in range(len(files) + 1):
                yield 'moveDictionary', [files, index, to]
        yield 'dictionariesForLookup', [[], []]
        for disabled in [[], [1], [2, 0], [0, 1, 2]]:
            # Reimport a dictionary to exercise the Swift asynchronous reload path.
            yield 'dictionariesForLookup', [files + [files[0]], disabled]
    elif unit in ('adapter', 'digest'):
        for data in [[], [0, 255], list(b'abc'), [-1], [256]] + [
                [j % 256 for j in range(n)] for n in [55, 56, 63, 64, 65, 128, 1024]]:
            yield 'digestBytes' if unit == 'adapter' else 'ripemd128', [data]
        if unit == 'adapter':
            for word in ['', 'cats', 'running', 'classES', 'fittest', 'studies', 'cafe\u0301s', '👍🏽ies']:
                yield 'inflectedForms', [word]
            for term in ['', 'book', 'books', 'jogging', 'loop', '语言', 'cafe\u0301', 'xyz', 'orphan']:
                yield 'lookupSample', [term, 'sample.mdx']
            yield 'lookupSample', ['book', 'missing.mdx']
            yield 'lookupSample', ['book', 'bad.txt']
            for key in ['media/word.wav', 'style.css', 'img/pixel%20icon.gif#first', 'missing.png']:
                yield 'lookupResourceSample', [key, 'sample.mdx']


def stage(unit, work):
    target = work / UNITS[unit]
    folder = target.parent
    folder.mkdir(parents=True)
    env = os.environ.copy()
    if unit in ('manager', 'adapter'):
        for original in (ROOT / READER).glob('*.swift'):
            shutil.copy(original, folder)
        for file in ('MDictDictionary.swift', 'MDictSearchIndex.swift'):
            shutil.copy(ROOT / SOURCE / file, folder)
        shutil.copy(HERE / 'Support.swift', folder)
        fixtures = folder if unit == 'adapter' else folder / 'fixtures'
        fixtures.mkdir(exist_ok=True)
        for sample in HERE.glob('sample.*'):
            shutil.copy(sample, fixtures)
        if unit == 'manager':
            for name in ('first.mdx', '词典.mdx'):
                shutil.copy(HERE / 'sample.mdx', fixtures / name)
            shutil.copy(HERE / 'sample.mdd', fixtures / 'orphan.mdd')
            (fixtures / 'bad.txt').write_text('unsupported')
    elif unit in ('log', 'digest'):
        shutil.copy(ROOT / UNITS[unit], folder / 'Original.swift')

    if unit == 'manager':
        # Keep MDictManager.swift byte-for-byte. Expose the SwiftUI collection
        # extensions through its existing Defaults import, while Storage.swift
        # supplies an isolated in-memory store instead of writing user defaults.
        shutil.copy(ROOT / UNITS[unit], folder / 'Original.swift')
        shutil.copy(FIXTURES / 'defaults.swift.in', folder / 'Storage.swift')
        module = work / 'Defaults.swift'
        module.write_text('@_exported import SwiftUI\n')
        subprocess.run(['swiftc', '-emit-module', '-module-name', 'Defaults',
                        '-emit-module-path', work / 'Defaults.swiftmodule', module], check=True)
        swiftc = work / 'compile-swift'
        swiftc.write_text('#!/bin/sh\nexec swiftc -I ' + shlex.quote(str(work)) + ' "$@"\n')
        swiftc.chmod(0o700)
        env['SWIFTC'] = str(swiftc)
    if unit == 'adapter':
        shutil.copy(ROOT / UNITS[unit], target)
    else:
        shutil.copy(FIXTURES / f'{unit}.swift.in', target)
    if unit in ('manager', 'adapter'):
        # Keep actual Swift implementation code with its JSON entry points for
        # rust-anything's source tracking and unit size comparison.
        sources = [ROOT / READER / 'MDictRIPEMD128.swift',
                   ROOT / SOURCE / 'MDictSearchIndex.swift',
                   ROOT / SOURCE / 'MDictDictionary.swift']
        for source in sources:
            (folder / source.name).unlink()
        target.write_text('\n'.join(p.read_text() for p in [target, *sources]))
    return env


def verify(unit, work, save):
    env = stage(unit, work)
    name = 'ra-mdict-' + unit
    crate = work / 'rust' / name

    # Rust Anything runs the drivers in a fresh scratch directory. Pass a
    # separate folder containing only MDX/MDD inputs to the Rust driver.
    rust_env = env.copy()
    if unit in ('manager', 'adapter'):
        rust_env['EASYDICT_MDICT_FIXTURES'] = str(work / 'fixtures')

    def cli(*args, original=False):
        return subprocess.run(['rust-anything', *args], cwd=work,
                              env=env if original else rust_env, check=True)

    cli('bridge', '.', UNITS[unit], '--name', name, '--end-state', 'scaffold')
    lines = [json.dumps({'fn': f, 'args': a}) + '\n' for f, a in inputs(unit)]
    (work / 'inputs.jsonl').write_text(''.join(lines))
    cli('record', crate, '--count', '0', '--inputs', 'inputs.jsonl', original=True)
    if unit == 'digest':
        # Compile only the exact byte-digest module shipped in the app.
        shutil.copy(RUST / 'mdict/src/digest.rs', crate / 'src')
        cargo = crate / 'Cargo.toml'
        dependency = next(line for line in (RUST / 'mdict/Cargo.toml').read_text().splitlines()
                          if line.startswith('ripemd ='))
        cargo.write_text(cargo.read_text().replace('[dependencies]', '[dependencies]\n' + dependency))
    elif unit != 'log':
        cargo = crate / 'Cargo.toml'
        cargo.write_text(cargo.read_text().replace(
            '[dependencies]', '[dependencies]\neasydict-mdict = { path = '
            + json.dumps(str(RUST / 'mdict')) + ' }'))
    if unit in ('manager', 'adapter'):
        folder = (work / UNITS[unit]).parent
        fixtures = folder if unit == 'adapter' else folder / 'fixtures'
        (work / 'fixtures').mkdir()
        for file in fixtures.glob('*'):
            if file.suffix in ('.mdx', '.mdd', '.txt'):
                shutil.copy(file, work / 'fixtures')
    port = HERE / 'port.rs' if unit == 'adapter' else FIXTURES / f'{unit}.rs'
    shutil.copy(port, crate / 'src/port.rs')
    cli('build', crate)
    cli('diff', crate)
    cli('gate', crate)
    for file in ('rust-anything.json', 'cases.jsonl'):
        path = RUST / name / file
        if save:
            path.parent.mkdir(exist_ok=True)
            if path.exists():
                raise FileExistsError(path)
            shutil.copy(crate / file, path)
        elif path.read_bytes() != (crate / file).read_bytes():
            raise ValueError(f'{name}/{file} differs from the Swift recording')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir', type=Path)
    parser.add_argument('--unit', choices=UNITS)
    parser.add_argument('--save', action='store_true', help='initial recording only')
    args = parser.parse_args()
    for name in [args.unit] if args.unit else UNITS:
        if args.work_dir:
            verify(name, args.work_dir.resolve() / name, args.save)
        else:
            with tempfile.TemporaryDirectory(prefix='mdict-ledger-') as work:
                verify(name, Path(work), args.save)
