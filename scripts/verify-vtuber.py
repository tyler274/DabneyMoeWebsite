"""Add contracts, never replacement implementations, to production Rust."""
from pathlib import Path
import os
import re
import subprocess
import sys

verus, temp = sys.argv[1:]
source = Path('applets/vtuber/crates/vtuber-studio/src/policy.rs').read_text()
contracts = {
    'cell': '''out < WIDTH * HEIGHT,
        x < WIDTH && y < HEIGHT ==> out == y * WIDTH + x''',
    'bilinear': '''out + WIDTH + 1 < WIDTH * HEIGHT,
        out % WIDTH < WIDTH - 1,
        x + 1 < WIDTH && y + 1 < HEIGHT ==> out == y * WIDTH + x''',
    'tile': '''out < ROWS * COLUMNS,
        x < COLUMNS && y < ROWS ==> out == y * COLUMNS + x''',
    'debit': '''match out {
            Some(v) => size <= remaining && v + size == remaining && v <= remaining,
            None => size > remaining,
        }''',
}
mutants = {
    'cell': ('x < WIDTH { x }', 'x <= WIDTH { x }'),
    'bilinear': ('y < HEIGHT - 1', 'y < HEIGHT'),
    'tile': ('x < COLUMNS', 'x <= COLUMNS'),
    'debit': ('size <= remaining', 'size < remaining'),
}


# Translate only this restricted sequence of JS integer guards and returns.
# No JS coercions: production supplies numeric state/event and a boolean owner.
media = Path('public/vtuber/studio/media/media.js').read_text()
steps = re.findall(r'function recordingStep\(state, event, current\) \{\n(.*?)\n\}', media, re.S)
if len(steps) != 1 or media.count('recordingStep(') != 3:
    sys.exit('Missing recording policy or production call')
source += '\npub fn recording_step(state: u32, event: u32, current: bool) -> u32 {\n'
for line in steps[0].splitlines():
    guard = re.fullmatch(r'  if \((!current|(?:state === [0-3] && )?event === [0-3])\) return (state|[0-3]);', line)
    if guard:
        condition, value = guard.groups()
        source += 'if ' + condition.replace('===', '==') + ' { return ' + value + '; }\n'
    elif line != '  return state;':
        sys.exit(f'Unsupported recording policy: {line}')
if not steps[0].endswith('  return state;') or steps[0].count('  return state;') != 1:
    sys.exit('Missing recording fallback')
source += 'state\n}\n'
contracts['recording_step'] = '''!current ==> out == state,
        state <= 3 ==> out <= 3,
        current ==> out == if event == 3 { 3 }
            else if state == 0 && event == 0 { 1 }
            else if state == 1 && event == 1 { 2 }
            else if state == 2 && event == 2 { 3 }
            else { state }'''
mutants['recording_step'] = ('if !current { return state; }', 'if current { return state; }')


def check(body, name):
    if re.search(r'#|!\s*[({\[]|\b(assume\w*|admit|axiom|external\w*|unsafe|uninterp|broadcast|proof|spec|requires|ensures|include|mod)\b', body):
        sys.exit('Unchecked construct in policy')
    for fn, condition in contracts.items():
        body, count = re.subn(rf'(pub fn {fn}\([^)]*\) -> )([\w<>]+) {{',
                              rf'\1(out: \2)\n    ensures {condition},\n{{', body)
        if count != 1:
            sys.exit(f'Missing or ambiguous policy: {fn}')
    path = Path(temp) / f'{name}.rs'
    path.write_text('use vstd::prelude::*;\nverus! {\n' + body + '\n}\n')
    result = subprocess.run([verus, '--crate-type=lib', str(path)], timeout=120,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    report = result.stdout.strip()
    n = len(contracts) + 4  # The four dimension constants are also verified.
    if name == 'production':
        print(report)
        if result.returncode or report != f'verification results:: {n} verified, 0 errors':
            sys.exit('Missing or failing proof')
    # Some NixOS hosts abort while unwinding rustc's final error diagnostic.
    # Only accept that exact trailer *after* the complete expected proof report.
    elif not ((result.returncode == 1 or (result.returncode == -6 and report.endswith(
              'fatal runtime error: failed to initiate panic, error 3, aborting'))) and
              'error: postcondition not satisfied' in report and f'/{name}.rs:' in report and
              'failed this postcondition' in report and
              f'verification results:: {n - 1} verified, 1 errors' in report.splitlines()):
        sys.exit(f'Expected exactly one failed {name} contract (exit {result.returncode}):\n{report}')
    else:
        print(f'Rejected {name} mutation (exit {result.returncode})')
        if result.returncode != 1:
            print(report, file=sys.stderr)
            if 'CI' in os.environ:
                sys.exit('Unexpected verifier exit in CI')


check(source, 'production')
for name, (before, after) in mutants.items():
    if source.count(before) != 1:
        sys.exit(f'Missing or ambiguous mutation: {name}')
    check(source.replace(before, after), name)
