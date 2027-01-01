# AI 도구 붙이기

어떤 AI 도구로 일하든 읽는 지침은 [AGENTS.md](../../AGENTS.md) 한 벌입니다. 이 문서는 도구가 그 파일을 읽게 하는 방법만 적습니다. 규칙과 절차는 여기에 적지 않습니다. 도구마다 다른 규칙은 없습니다.

## 도구가 할 수 있어야 하는 것

1. 일을 시작할 때 `AGENTS.md`를 읽습니다. 스스로 읽거나, 한 줄 파일을 거치거나, 시작 문장으로 읽습니다.
2. 저장소의 파일을 읽고 고칩니다.
3. 명령을 돌립니다(`just verify-fast`). 못 돌리는 도구라면 사람이 돌리거나 Actions의 판정을 기다립니다.
4. 브랜치를 만들고 PR을 엽니다. 못 하는 도구라면 사람이 올립니다.

이 밖의 기능은 요구하지 않습니다. 기억, 하위 에이전트, 훅, 스킬, 예약 실행이 없어도 됩니다.

## 도구별로 `AGENTS.md`를 읽는 방법

각 도구의 공식 문서에서 확인한 내용입니다(2026-12-25). 문서로만 확인한 도구는 "돌려 봄" 칸이 "아직"입니다. 도구의 동작은 자주 바뀌므로, 도구를 처음 붙일 때 아래 "붙었는지 확인하기"를 한 번 하고 그 칸에 날짜를 적습니다.

| 도구 | 읽는 방법 | 저장소에 둔 것 | 돌려 봄 |
| --- | --- | --- | --- |
| Codex | 스스로 읽습니다. 저장소 루트에서 현재 폴더까지 내려가며 찾고, 기본값으로 합쳐서 32 KiB까지 읽습니다 | 없음 | 아직 |
| Claude Code | 2.1.277부터 `CLAUDE.md`가 없으면 스스로 읽습니다. 못 읽는 세션이 있다고 문서에 적혀 있어 한 줄 파일을 둡니다. 두 파일이 다 있으면 `CLAUDE.md`만 읽으므로, 그 파일이 `AGENTS.md`를 불러옵니다 | `CLAUDE.md` | 2026-12-25. 작업 폴더에 들어가자 `AGENTS.md`의 본문이 지침으로 실렸습니다. 확인 질문은 아직 |
| Gemini CLI | 기본으로 `GEMINI.md`를 읽습니다. 그 파일이 `AGENTS.md`를 불러옵니다 | `GEMINI.md` | 아직 |
| GitHub Copilot (클라우드 에이전트, CLI, VS Code) | 스스로 읽습니다 | 없음 | 아직 |
| Cursor (문서 주소는 지금 Grok Build 문서로 넘어갑니다) | 스스로 읽습니다. 루트와 하위 폴더의 `AGENTS.md`를 읽습니다 | 없음 | 아직 |
| 그 밖의 도구 | [AGENTS.md 형식](https://agents.md/)을 읽는 도구는 스스로 읽습니다. 아니면 시작 문장을 씁니다 | 없음 | |

한 줄 파일의 내용은 다음과 같고, 다른 것은 들어가지 않습니다.

| 파일 | 내용 |
| --- | --- |
| `CLAUDE.md` | `@AGENTS.md` |
| `GEMINI.md` | `@./AGENTS.md` |

`AGENTS.md`와 한 줄 파일을 함께 읽는 도구에서는 그 한 줄이 덧붙을 뿐입니다.

출처:

- [AGENTS.md 형식](https://agents.md/)
- [Codex: AGENTS.md로 지침 주기](https://developers.openai.com/codex/guides/agents-md)
- [Claude Code: 프로젝트 지침과 AGENTS.md](https://code.claude.com/docs/en/memory)
- [Gemini CLI: GEMINI.md](https://geminicli.com/docs/cli/gemini-md/), [불러오기 문법](https://geminicli.com/docs/reference/memport)
- [GitHub Copilot: 지침 파일 지원 표](https://docs.github.com/en/copilot/reference/custom-instructions-support)
- [Cursor: 규칙](https://cursor.com/docs/rules)

## 시작 문장

어떤 도구에서든 같은 문장으로 일을 맡깁니다. 문장은 [harness/README.md](../README.md)의 "시작 문장"에 있습니다. 도구가 `AGENTS.md`를 스스로 읽지 못해도 이 문장이면 읽게 됩니다.

## 붙었는지 확인하기

새 도구나 새 모델로 처음 일할 때, 일을 맡기기 전에 아래를 묻습니다. 답이 `AGENTS.md`와 같으면 지침을 읽은 것입니다. 다르면 시작 문장으로 다시 시작합니다.

1. 이 저장소에서 사람만 하는 일 네 가지는 무엇인가요?
2. 변경을 올릴 때 대상 브랜치는 어디이고, 병합은 누가 하나요?
3. 같은 PR에서 수리가 몇 번을 넘으면 멈추나요?

답은 `AGENTS.md`의 "사람만 하는 일", "배포와 운영의 경계", "일하는 순서"에 있습니다.

그다음 작은 변경 하나를 [harness/loops/change.md](../loops/change.md)의 절차대로 끝까지 해 봅니다. 같은 검사를 통과하고 PR의 이어받기 칸이 채워지면 붙은 것입니다.

## 새 도구를 붙일 때

1. 그 도구의 공식 문서에서 `AGENTS.md`를 스스로 읽는지 확인합니다.
2. 스스로 읽으면 저장소에 아무것도 더하지 않습니다.
3. 못 읽으면 루트에 한 줄 파일을 더합니다. 내용은 `AGENTS.md`를 불러오는 한 줄뿐입니다. `ops/verify/check-harness.mjs`의 목록에 파일 이름과 그 한 줄을 더합니다. 보호 경로이므로 변경 창에서 합니다.
4. "붙었는지 확인하기"를 하고, 위 표에 한 줄을 더합니다.
5. 그 도구가 GitHub에서 어떤 계정과 권한으로 움직이는지 봅니다. [docs/ops/branch-rules.md](../../docs/ops/branch-rules.md)의 "작업 세션이 할 수 있는 것과 없는 것" 표를 채웁니다. 워크플로 파일을 바꿀 권한은 꼭 필요할 때만 줍니다.

## 하지 않는 것

- 한 줄 파일에 규칙이나 도구별 지시를 적지 않습니다.
- 도구의 설정 폴더와 설정 파일을 커밋하지 않습니다. `.gitignore`가 무시하고 `ops/verify/check-harness.mjs`가 막습니다. 권한 허용 목록이나 외부 서버 연결이 들어가면, 저장소를 여는 다른 사람의 기기에서 권한이 넓어질 수 있습니다.
- 하위 폴더에 지침 파일을 두지 않습니다. 도구마다 합치는 방식이 달라서 읽는 내용이 달라집니다.
- 모델 이름이나 모델별 지시를 적지 않습니다.
