"""Copies the records of a run to this folder. export.py <run folder> <model names, split by |> <other names, split by |>
Paths become PATH, model files MODEL_FILE, names that the naming check rejects NAME.
A word with a model name goes whole, of other names only the name itself. Numbers stay."""
import hashlib, os, re, sys
W = sys.argv[1].rstrip('/')
HERE = os.path.dirname(os.path.abspath(__file__))
FILES = {
    'machine.txt': 'logs/machine.txt', 'memory-coder.txt': 'logs/rows30.txt', 'rounds-coder.txt': 'logs/rounds.txt',
    'fit-coder.txt': 'logs/fit30.txt', 'fit-params-other.txt': 'logs/fitparams.txt', 'fit-server-other.txt': 'logs/fitserver.txt',
    'memory-other.txt': 'logs/table.txt', 'bench-other-1.txt': 'logs/bench_part1.txt', 'bench-other-2.txt': 'logs/bench_part2.txt',
    'calculated.txt': 'logs/calc3.txt', 'calculate.py': 'calc3.py', 'tokens.json': 'ctx/tokens.json',
    'fit-slots.txt': 'fit-slots.txt', 'memory-slots.txt': 'memory-slots.txt', 'tools/slots.py': 'run2_slots.py', 'tools/slots.sh': 'slots.sh',
    'chats-8192.txt': 'ctx/live-8192.txt', 'chats-16384.txt': 'ctx/live-16384.txt',
}
for n in ('run', 'row', 'rounds', 'ctxm'):
    FILES[f'tools/{n}.py'] = f'v2/{n}.py'
for n in ('slots-1', 'slots-2', 'slots-auto', 'slots-2-of-8192', 'cpu-moe'):
    FILES[f'server/{n}.log'] = f'logs/{n}.log'
for n in ('4096', '8192', '8192-code', '12288', '16384', '16384-code', '24320', '32768'):
    FILES[f'server/memory-{n}.log'] = f'logs/row-coder30-q3ks-{n}.log'
RULES = [(re.escape(W) + r'/models/[\w.-]+\.gguf', 'MODEL_FILE'), (r'models/[\w.-]+\.gguf', 'MODEL_FILE'), (re.escape(W), 'PATH'),
         (r'/home/user/vexcoder', 'REPO'), (r'/tmp/[^\s"\',]*', 'PATH'), (r'coder30-q3ks', 'coder'), (r'\boss20\b', 'moe20b'), (r'\boss_', 'moe20b_'),
         (r'\bq8\b', 'dense8b'), (rf'(?i)\S*(?:{sys.argv[2]})\S*', 'NAME'), (rf'(?i)(?:{sys.argv[3]})', 'NAME')]
sums = []
for name, source in FILES.items():
    if not os.path.exists(f'{W}/{source}'):
        continue
    raw = open(f'{W}/{source}', 'rb').read()
    text = raw.decode()
    for old, new in RULES:
        text = re.sub(old, new, text)
    text = '\n'.join(line.rstrip() for line in text.rstrip().split('\n')) + '\n'
    os.makedirs(os.path.dirname(f'{HERE}/{name}'), exist_ok=True)
    open(f'{HERE}/{name}', 'w').write(text)
    sums.append((name, hashlib.sha256(raw).hexdigest()))
open(f'{HERE}/ORIGINAL-SHA256SUMS', 'w').write(''.join(f'{h}  {n}\n' for n, h in sorted(sums)))
