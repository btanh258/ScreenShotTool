"""Prepare a reproducible Windows release without writing to the default branch."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib


REPO = 'btanh258/ScreenShotTool'
MAIN = 'refs/heads/main'
MANIFEST = Path('rust/Cargo.toml')
LOCK = Path('rust/Cargo.lock')
INPUTS = ['rust', 'LICENSE']
STABLE = re.compile(r'v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}')


def run(*args):
    return subprocess.check_output(args, encoding='utf-8').strip()


def git(*args):
    return run('git', *args)


def version(tag):
    if not STABLE.fullmatch(tag):
        raise ValueError(f'Not a stable release: {tag}')
    parts = tuple(map(int, tag[1:].split('.')))
    if max(parts) > 65535:
        raise ValueError('Windows version components must fit in 16 bits')
    return parts


def newest(tags):
    return max((t for t in tags if STABLE.fullmatch(t)), key=version, default=None)


def crate():
    manifest = tomllib.loads(MANIFEST.read_text(encoding='utf-8'))['package']
    packages = tomllib.loads(LOCK.read_text(encoding='utf-8'))['package']
    locked = [p['version'] for p in packages if p['name'] == 'screenshottool' and 'source' not in p]
    if manifest['name'] != 'screenshottool' or locked != [manifest['version']]:
        raise ValueError('Cargo.toml and Cargo.lock must agree on screenshottool')
    tag = 'v' + manifest['version']
    version(tag)
    return tag


def stamp(old, tag):
    # Change only the local package, never dependencies sharing its version.
    for path, section in [(MANIFEST, r'\[package\]'), (LOCK, r'\[\[package\]\]')]:
        text = path.read_text(encoding='utf-8')
        pattern = rf'(?m)^({section}\nname = "screenshottool"\nversion = "){re.escape(old[1:])}"$'
        text, count = re.subn(pattern, rf'\g<1>{tag[1:]}"', text)
        if count != 1:
            raise ValueError(f'Expected one local package in {path}')
        path.write_text(text, encoding='utf-8', newline='\n')
    if crate() != tag:
        raise ValueError('Version stamp failed')


def notes_for(tag):
    return Path('docs/releases') / f'{tag}.md'


def source_ref(tag):
    target = f'refs/tags/{tag}'
    if git('log', '-1', '--format=%s', target) != f'Package {tag} from main':
        return target
    # A retry may only restore metadata and notes, never switch the code or
    # publication scripts to an unrelated tree based on a commit title alone.
    parent = target + '^'
    changed = set(git('diff', '--name-only', parent, target).splitlines())
    allowed = {p.as_posix() for p in (MANIFEST, LOCK, notes_for(tag))}
    if not changed or not changed <= allowed:
        raise ValueError(f'Unexpected files in release commit for {tag}')
    return parent


def write_notes(tag, previous):
    path = notes_for(tag)
    if path.exists():
        return
    base = f'https://github.com/{REPO}'
    header = f'## ScreenShotTool {tag[1:]} cho Windows 10/11 x64'
    link = f'[Tải ScreenShotTool.exe]({base}/releases/download/{tag}/ScreenShotTool.exe)'
    lines = [header, '', f'{link} hoặc chọn **Kiểm tra cập nhật** trong menu khay.', '', '### Thay đổi', '']
    # Use a plain-text code span for each subject. Never evaluate commit text as shell or Actions syntax.
    revs = [f'{previous}..HEAD'] if previous else ['HEAD']
    for line in git('log', '--no-merges', '-20', '--format=%h %s', *revs, '--', *INPUTS).splitlines():
        lines.append('- `' + line.replace('`', "'") + '`')
    if previous:
        lines.extend(['', f'[Xem thay đổi từ {previous}]({base}/compare/{previous}...{tag})'])
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('\n'.join(lines) + '\n', encoding='utf-8')


def prepare(ref, published, validate=False):
    current = crate()
    previous = newest(published)
    if ref.startswith('refs/tags/'):
        tag = ref.removeprefix('refs/tags/')
        if tag != current or git('rev-parse', ref + '^{commit}') != git('rev-parse', 'HEAD'):
            raise ValueError('Tag, checkout and crate version must match')
        if not validate and previous and version(tag) <= version(previous):
            return None
        return tag
    if ref != MAIN:
        raise ValueError('Select main or a stable tag')

    if previous:
        # Auto patches are tag-only commits. Compare against their actual main
        # parent so re-runs and README-only changes cannot create new patches.
        base = source_ref(previous)
        if not git('diff', '--name-only', base, 'HEAD', '--', *INPUTS):
            print('No unreleased application or license changes.')
            return None

    tag = current
    if previous and version(current) <= version(previous):
        major, minor, patch = version(previous)
        tag = f'v{major}.{minor}.{patch + 1}'
        version(tag)
    if tag in git('tag', '--list', tag).splitlines():
        # Recover a failed upload by rebuilding the exact tagged source. Do
        # not reuse a version reserved by another commit or move its tag.
        target = f'refs/tags/{tag}'
        head = git('rev-parse', 'HEAD')
        if git('rev-parse', source_ref(tag) + '^{commit}') != head:
            raise ValueError(f'{tag} already exists. Finish its tag workflow first.')
        git('checkout', '--detach', target)
        if crate() != tag:
            raise ValueError('Existing tag has inconsistent metadata')
        return tag

    if current != tag:
        stamp(current, tag)
    write_notes(tag, previous)
    git('add', '--', str(MANIFEST), str(LOCK), str(notes_for(tag)))
    if git('diff', '--cached', '--name-only'):
        git('checkout', '--detach', 'HEAD')
        git('-c', 'user.name=github-actions[bot]', '-c',
            'user.email=41898282+github-actions[bot]@users.noreply.github.com',
            'commit', '-m', f'Package {tag} from main')
    return tag


def public_tags():
    pages = json.loads(run('gh', 'api', '--paginate', '--slurp', f'repos/{REPO}/releases?per_page=100'))
    return [r['tag_name'] for page in pages for r in page if not r['draft'] and not r['prerelease']]


def output(key, value, file='GITHUB_OUTPUT'):
    with open(os.environ[file], 'a', encoding='utf-8') as stream:
        print(f'{key}={value}', file=stream)


def publish_tag(ref, sha, tag):
    if tag != crate() or git('status', '--porcelain', '--untracked-files=no'):
        raise ValueError('The tested tree or version changed')
    latest = newest(public_tags())
    if latest and version(tag) <= version(latest):
        print('Already published or superseded.')
        return False
    target = f'refs/tags/{tag}'
    if ref == MAIN:
        if git('ls-remote', 'origin', MAIN).split()[0] != sha:
            print('A newer main push superseded this run.')
            return False
        if git('rev-parse', 'HEAD') != sha and (
            git('rev-parse', 'HEAD^') != sha or git('log', '-1', '--format=%s') != f'Package {tag} from main'
        ):
            raise ValueError('Release is not based on the requested main commit')
        # A non-forced refspec fails closed on concurrent or conflicting tags.
        git('-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential',
            'push', 'origin', f'HEAD:{target}')
    elif ref != target:
        raise ValueError('Not a release ref')
    refs = git('ls-remote', 'origin', target, target + '^{}').splitlines()
    remote = {name: obj for obj, name in (line.split() for line in refs)}
    if remote.get(target + '^{}', remote.get(target)) != git('rev-parse', 'HEAD'):
        raise ValueError('Remote tag does not point at the tested commit')
    return True


if __name__ == '__main__':
    if os.environ['GITHUB_REPOSITORY'] != REPO:
        raise SystemExit('Refusing to publish outside the official repository')
    ref, sha = os.environ['GITHUB_REF'], os.environ['GITHUB_SHA']
    if sys.argv[1:] == ['--publish-tag']:
        if publish_tag(ref, sha, os.environ['RELEASE_TAG']):
            output('ready', 'true')
    elif len(sys.argv) == 1:
        if git('rev-parse', 'HEAD') != sha or git('status', '--porcelain', '--untracked-files=no'):
            raise SystemExit('Expected a clean checkout of the requested commit')
        tag = prepare(ref, public_tags(), os.environ.get('VALIDATE_ONLY') == 'true')
        if tag:
            print(f'Testing {tag} at {git("rev-parse", "HEAD")}')
            output('tag', tag)
            output('RELEASE_TAG', tag, 'GITHUB_ENV')
            output('RELEASE_DIR', f'dist/release/{tag}', 'GITHUB_ENV')
    else:
        raise SystemExit('Unexpected release arguments')
