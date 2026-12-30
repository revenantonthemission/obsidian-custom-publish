# 보호 경로

아래 경로는 **변경 창**에서만 바꿉니다. 변경 창은 소유자가 여는, 보호 경로를 바꾸기 위한 PR입니다. 다른 일을 하는 PR(기능, 글, 개선)은 이 경로를 함께 건드리지 않습니다.

이유는 두 가지입니다. 사람이 손으로 한 검토를 무효로 만드는 변경을 한 번에 모으기 위해서, 그리고 판정하는 쪽과 판정받는 쪽을 같은 PR에서 함께 바꾸지 못하게 하기 위해서입니다.

## 목록

| 경로 | 왜 보호하나 |
| --- | --- |
| `site/package.json`, `site/package-lock.json`, `site/astro.config.mjs` | 수동 접근성 검토 기록에 묶여 있습니다. 바꾸면 `test:e2e`가 실패하고 16개 상태를 사람이 다시 검토해야 합니다 |
| `site/scripts/profile/accessibility-review-contract.mjs`와 그 파일이 나열한 소스 | 같은 이유. 묶인 파일의 정확한 목록은 그 파일의 `REVIEW_SUBJECT_SOURCE_FILES`, `REVIEW_SUBJECT_SOURCE_DIRECTORIES`입니다 |
| `.node-version` | 검토 기록이 Node의 정확한 버전에 묶여 있습니다. 올리는 절차는 `docs/ops/verification.md`에 있습니다 |
| `site/verification/` | 사람이 서명한 기록입니다. 에이전트는 쓰지 않습니다 |
| `.github/` | 판정자 자신입니다. 권한과 비밀의 경계가 여기 있습니다 |
| `Jenkinsfile` | 야간 작업의 정의입니다. 그 Verify 단계가 브라우저 검사의 판정자이고, 이 파일이 볼트가 있는 Mac에서 무엇이 도는지와 무엇이 발행되는지를 정합니다. 바꾼 뒤에는 밤을 기다리지 않고 Jenkins에서 한 번 돌려 봅니다 |
| `ops/verify/`, `Justfile`의 `verify` 계열 레시피 | "검증됨"의 정의입니다 |
| `site/scripts/crossunit/known-broken-links.json`과 그 밖의 허용 목록, 임계값 | 넓히면 검사가 약해집니다 |
| `AGENTS.md`, `harness/` | 지침 자체입니다 |
| `CLAUDE.md`, `GEMINI.md` | `AGENTS.md`를 불러오는 한 줄 파일입니다. 한 줄 말고 다른 것이 들어가면 그 도구만 다른 지침을 읽게 됩니다. `ops/verify/check-harness.mjs`가 내용을 대조합니다 |
| `docs/decisions/` | 결정 기록입니다. 결정은 소유자가 합니다 |

콘텐츠 스키마, 전시물 계약, 점수판의 측정 코드는 생기는 대로 이 표에 더합니다.

## 변경 창의 규칙

- 수동 접근성 재검토를 부르는 변경은 단계마다 한 번의 창에 모읍니다. Node를 올리는 일도 같은 창에 넣습니다.
- 창을 여는 PR은 무엇을 왜 바꾸는지, 어떤 검토가 다시 필요한지 적습니다.
- 검사를 느슨하게 하는 변경(테스트 삭제, skip 추가, 허용 목록 확대, 임계값 완화)은 그 한 가지를 PR의 제목에 드러냅니다.

## 지금 이 규칙을 지키게 하는 것

브랜치 규칙과 경로 검사가 켜지기 전까지는 리뷰가 지킵니다. 켜진 뒤의 상태는 `docs/ai/STATE.md`에 적습니다.
