# Replay over a project graph

Repository: `\\?\C:\Development\repos\CircleAI`
Root project: `src/CircleAI.Hosting/CircleAI.Hosting.csproj`

STALE is what the timestamp rule would rebuild: the projects this commit
touched, plus everything downstream of them. REBUILT is what identity did.

| Commit | Graph | Stale | Rebuilt | Avoided | Seconds | Subject |
| --- | --- | --- | --- | --- | --- | --- |
| `36facaee` | 8 | 8 | 8 | **0** | 25.2 | A transcript is kept, and the live catal (baseline: nothing on the shelf) |
| `87d08785` | 8 | 4 | 2 | **2** | 6.3 | The phone leaked its own thinking, and r |
| `4e84b5ef` | 8 | 8 | 0 | **8** | 0.4 | samples/ says what it is [skip ci] |
| `28734bd6` | 8 | 4 | 3 | **1** | 10.7 | Seeing: four defects between the button  |
| `ac0d4ab4` | 8 | 8 | 4 | **4** | 13.3 | One capability answer for both heads, an |
| `f95260af` | 8 | 2 | 2 | **0** | 7.9 | 1,378 skills into embedded SQLite, compo |
| `eddf08ac` | 8 | 8 | 8 | **0** | 24.0 | Make the Blazor Android head answer, and |
| `4989f10e` | 8 | 2 | 2 | **0** | 10.9 | Run a typed tool call instead of printin |
| `2f4b8420` | 8 | 2 | 1 | **1** | 5.9 | Answer a plain sum from the engine, not  |
| `aef6e850` | 8 | 1 | 1 | **0** | 6.0 | Run the tool the engine chose, so a 0.6B |
| `6d065b7c` | 8 | 1 | 1 | **0** | 7.1 | Format a tool result in the engine — the |
| `0667f4ff` | 8 | 2 | 2 | **0** | 8.6 | Services need skills: ship an in-repo co |
| `cfa69cb1` | 8 | 2 | 0 | **2** | 0.4 | Consumer pack Wave 1: 8 everyday-life sk |
| `9f97dfe0` | 8 | 2 | 2 | **0** | 8.4 | Skills: user-uploaded skills go to a wri |
| `0d819fab` | 8 | 2 | 2 | **0** | 8.3 | Consumer pack: run from a prebuilt SQLit |
| `9b570ee2` | 8 | 2 | 0 | **2** | 0.4 | Consumer pack: finish all waves - a skil |
| `ed0f481b` | 8 | 2 | 1 | **1** | 3.9 | Consumer pack: consumer.db is the source |
| `571e5859` | 8 | 2 | 2 | **0** | 8.8 | Consumer pack: harden the SQLite open (r |
| `856d2163` | 8 | 2 | 2 | **0** | 8.2 | Slice 0: Circle AI self-healing sense +  |
| `48a53c20` | 8 | 1 | 1 | **0** | 5.9 | Slice 1: expose self-healing + catalogue |
| `db9502bf` | 8 | 1 | 1 | **0** | 5.2 | MVP: app self-healing + Wolverine dashbo |
| `aa142a4d` | 8 | 8 | 8 | **0** | 24.4 | Runtime model catalogue (any connection, |
| `fdb27a5b` | 8 | 4 | 3 | **1** | 11.2 | Everything on by default: mmap + prefix  |
| `c2432b35` | 8 | 4 | 3 | **1** | 11.5 | Reconcile-on-boot: the catalogue learns  |
| `dc6932a8` | 8 | 4 | 3 | **1** | 11.0 | Housekeeping: shed a model a better one  |
| `db3f7f86` | 8 | 4 | 3 | **1** | 11.5 | Per-model mmap: on where a model needs i |
| `cbc8968e` | 8 | 4 | 1 | **3** | 3.5 | Default to a model that answers fast; a  |
| `a2f24202` | 8 | 4 | 3 | **1** | 11.5 | Lock in the mmap fix: kvcache_mmap OFF i |
| `502ed44e` | 8 | 4 | 4 | **0** | 15.0 | Cut CircleAI.Inference 3.6.0 — the mmap  |
| `060bc68e` | 8 | 8 | 8 | **0** | 24.5 | Strip per-project <Version>: Directory.B |

## What moved, after the baseline

- `87d08785` — CircleAI.Inference, CircleAI.Memory
- `28734bd6` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `ac0d4ab4` — CircleAI.Core, CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `f95260af` — CircleAI.Skills, CircleAI.Hosting
- `eddf08ac` — CircleAI.Core, CircleAI.Inference, CircleAI.Embeddings, CircleAI.Search, CircleAI.Memory, CircleAI.Skills, CircleAI.Tools, CircleAI.Hosting
- `4989f10e` — CircleAI.Tools, CircleAI.Hosting
- `2f4b8420` — CircleAI.Hosting
- `aef6e850` — CircleAI.Hosting
- `6d065b7c` — CircleAI.Hosting
- `0667f4ff` — CircleAI.Skills, CircleAI.Hosting
- `9f97dfe0` — CircleAI.Skills, CircleAI.Hosting
- `0d819fab` — CircleAI.Skills, CircleAI.Hosting
- `ed0f481b` — CircleAI.Skills
- `571e5859` — CircleAI.Skills, CircleAI.Hosting
- `856d2163` — CircleAI.Skills, CircleAI.Hosting
- `48a53c20` — CircleAI.Hosting
- `db9502bf` — CircleAI.Hosting
- `aa142a4d` — CircleAI.Core, CircleAI.Inference, CircleAI.Embeddings, CircleAI.Search, CircleAI.Memory, CircleAI.Skills, CircleAI.Tools, CircleAI.Hosting
- `fdb27a5b` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `c2432b35` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `dc6932a8` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `db3f7f86` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `cbc8968e` — CircleAI.Inference
- `a2f24202` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Hosting
- `502ed44e` — CircleAI.Inference, CircleAI.Embeddings, CircleAI.Memory, CircleAI.Hosting
- `060bc68e` — CircleAI.Core, CircleAI.Inference, CircleAI.Embeddings, CircleAI.Search, CircleAI.Memory, CircleAI.Skills, CircleAI.Tools, CircleAI.Hosting

