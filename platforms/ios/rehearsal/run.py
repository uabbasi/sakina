"""Rehearse update and rollback with fresh simulator-only identities and fictional files."""
import argparse
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import time
import uuid


def run(*args):
    subprocess.run(args, check=True)


def clone(source, target, identifier):
    shutil.copytree(source, target, symlinks=True,
                    ignore=shutil.ignore_patterns('PlugIns', '_CodeSignature', 'embedded.mobileprovision'))
    plist = target / 'Info.plist'
    info = plistlib.loads(plist.read_bytes())
    binary = target / info['CFBundleExecutable']
    if 'platform IOSSIMULATOR' not in subprocess.check_output(['xcrun', 'vtool', '-show-build', binary], text=True):
        raise ValueError('Expected an iOS simulator build')
    info['CFBundleIdentifier'] = identifier
    info['CFBundleDisplayName'] = 'Upgrade rehearsal'
    info.pop('CFBundleURLTypes', None)
    plist.write_bytes(plistlib.dumps(info))
    run('codesign', '--force', '--sign', '-', target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('simulator', type=uuid.UUID)
    parser.add_argument('legacy', type=Path)
    parser.add_argument('--target', type=Path, default=Path('target'))
    args = parser.parse_args()
    device = str(args.simulator).upper()
    identifier = 'org.sakina.rehearsal.run' + uuid.uuid4().hex
    simctl = ['xcrun', 'simctl']
    query = [*simctl, 'get_app_container', device, identifier, 'data']
    if subprocess.run(query, capture_output=True).returncode == 0:
        raise RuntimeError('Expected a fresh rehearsal ID')
    out = args.target / 'rehearsal' / identifier
    out.mkdir(parents=True)
    old = out / 'Reference.app'
    new = out / 'Replacement.app'
    clone(args.legacy, old, identifier)
    clone(args.target / 'ios/sim/debug/SakinaRune.app', new, identifier)

    def container():
        return Path(subprocess.check_output(query, text=True).strip())

    def reference():
        run(*simctl, 'install', device, old)
        run(*simctl, 'launch', device, identifier)
        time.sleep(3)
        run(*simctl, 'terminate', device, identifier)

    reference()
    files = {
        'Library/Application Support/Sakina/statement.json':
            '{"rows":[{"date":"3/2/2026","amount":12.34,"description":"Book"}]}',
        'Library/Application Support/Sakina/portfolio.json':
            '{"positions":[],"balances":[{"date":"2026-02-10","account":"Card","accountClass":"Liability","accountID":"cc1","balance":25}]}',
        'Library/Application Support/Sakina/Daybook/journal.json':
            '{"schemaVersion":3,"exportedAtEpochMillis":1780000000000,"settings":{},"sessions":[],"weights":[{"weightKg":74,"recordedEpochMillis":1780000000000,"createdEpochMillis":1780000000000}]}',
        'Documents/Notes/Classes/Plan.md': 'Day one\n',
        'Documents/Notes/Sakina Tasks.md':
            '- [ ] Print handouts <!-- sakina-task:11111111-1111-4111-8111-111111111111 -->\n',
    }
    root = container()
    for name, contents in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(contents.encode())
    run(*simctl, 'install', device, new)
    source = Path(__file__).parent
    shutil.copytree(source.parent / 'smoke' / 'Host', out / 'Host')
    shutil.copy(source.parent / 'smoke' / 'project.yml', out)
    (out / 'Tests').mkdir()
    (out / 'Tests/Upgrade.swift').write_text(
        (source / 'Upgrade.swift').read_text().replace('__REHEARSAL_ID__', identifier))
    run('xcodegen', 'generate', '--spec', out / 'project.yml')
    run('xcodebuild', '-project', out / 'RuneSmoke.xcodeproj', '-scheme', 'RuneSmoke',
        '-destination', 'platform=iOS Simulator,id=' + device, '-derivedDataPath', out / 'derived',
        '-parallel-testing-enabled', 'NO', 'test')

    def verify():
        root = container()
        for name, contents in files.items():
            if (root / name).read_bytes() != contents.encode():
                raise RuntimeError('Changed original ' + name)
        workspace = root / 'Library/Application Support/org.sakina.rune'
        data = json.loads((workspace / 'workspace.json').read_bytes())
        if any(len(items) != 1 for items in (data['journal']['weights'],
                data['finance']['transactions'], data['finance']['balances'])):
            raise RuntimeError('Unexpected record count')
        for name in ('Classes/Plan.md', 'Sakina Tasks.md'):
            if (workspace / data['apple_notes'] / name).read_bytes() != files['Documents/Notes/' + name].encode():
                raise RuntimeError('Unexpected note copy')

    verify()
    reference()
    verify()
    print('Verified simulator update, explicit review, restart, rollback and original files.')


if __name__ == '__main__':
    main()
