# 보호 경로

아래 경로는 **변경 창**에서만 바꿉니다. 변경 창은 소유자가 승인한, 보호 경로를 바꾸기 위한 PR입니다. 다른 일을 하는 PR(기능, 글, 개선)은 이 경로를 함께 건드리지 않습니다.

이유는 두 가지입니다. 사람이 손으로 한 검토를 무효로 만드는 변경을 한 번에 모으기 위해서, 그리고 판정하는 쪽과 판정받는 쪽을 같은 PR에서 함께 바꾸지 못하게 하기 위해서입니다.

## 목록

검사가 쓰는 정확한 목록은 [ops/verify/protected-paths.txt](../../ops/verify/protected-paths.txt)입니다. 아래 표는 그 목록의 이유입니다. 표와 목록이 어긋나면 테스트가 실패합니다.

| 경로 | 왜 보호하나 |
| --- | --- |
| `AGENTS.md`, `harness/` | 지침 자체입니다 |
| `CLAUDE.md`, `GEMINI.md` | `AGENTS.md`를 불러오는 한 줄 파일입니다. 한 줄 말고 다른 것이 들어가면 그 도구만 다른 지침을 읽게 됩니다. `ops/verify/check-harness.mjs`가 내용을 대조합니다 |
| `.github/` | 판정자 자신입니다. 권한과 비밀의 경계가 여기 있습니다 |
| `Justfile`, `ops/verify/` | "검증됨"의 정의입니다. `Justfile`은 통째로 보호합니다. 경로 검사는 파일 안을 보지 않고, 어느 줄을 고쳐도 `verify` 레시피의 뜻이 달라질 수 있기 때문입니다 |
| `site/playwright.config.ts`, `site/playwright.crossunit.config.ts`, `site/playwright.hig.config.ts`, `site/vitest.config.ts`, `site/vitest.pbt.config.ts` | 어떤 테스트가 도는지를 정합니다 |
| `site/scripts/crossunit/` | 콘텐츠 검사(링크 스윕)와 그 허용 목록 `known-broken-links.json`입니다. 넓히면 검사가 약해집니다 |
| `site/scripts/profile/asset-budget.mjs`, `site/scripts/profile/font-allowlist.json` | 용량 한도와 글꼴 허용 목록입니다. 같은 이유입니다 |
| `Jenkinsfile` | 야간 작업의 정의입니다. 그 Verify 단계가 브라우저 검사의 판정자이고, 이 파일이 볼트가 있는 Mac에서 무엇이 도는지와 무엇이 발행되는지를 정합니다. 바꾼 뒤에는 밤을 기다리지 않고 Jenkins에서 한 번 돌려 봅니다 |
| `ops/watch/`, `site/scripts/post-deploy-check.mjs`, `site/scripts/slo-report.mjs`, `site/scripts/check-drift.mjs`, `site/config/drift-baseline.json` | 발행된 사이트와 운영 구성을 판정하고 재는 쪽입니다. 배포 뒤 점검은 실패하면 되돌리기까지 합니다 |
| `site/src/lib/html-allowlist.ts` | 글에 적은 HTML 가운데 페이지에 실어도 되는 것의 목록입니다. 사이트에 응답 머리말(Content-Security-Policy)이 없어 이 목록이 유일한 막이입니다. 넓히는 변경은 PR의 제목에 적습니다 |
| `site/verification/` | 사람이 서명한 기록입니다. 에이전트는 쓰지 않습니다 |
| `docs/decisions/` | 결정 기록입니다. 결정은 소유자가 합니다 |
| `.node-version` | 수동 접근성 검토 기록이 Node의 정확한 버전에 묶여 있습니다. 올리는 절차는 `docs/ops/verification.md`에 있습니다 |
| `site/package.json`, `site/package-lock.json`, `site/astro.config.mjs` | 수동 접근성 검토 기록에 묶여 있습니다. 바꾸면 `test:e2e`가 실패하고 16개 상태를 사람이 다시 검토해야 합니다 |
| `site/scripts/profile/accessibility-review-contract.mjs` | 같은 이유입니다. 이 파일이 `REVIEW_SUBJECT_SOURCE_FILES`와 `REVIEW_SUBJECT_SOURCE_DIRECTORIES`로 나열한 소스도 모두 보호합니다. 주요 레이아웃, 내비게이션, 공통 스타일이 여기에 듭니다 |

콘텐츠 스키마, 전시물 계약, 점수판의 측정 코드는 생기는 대로 표와 목록에 함께 더합니다.

테스트 파일은 보호 경로가 아닙니다. 기능을 고치면 테스트도 함께 고쳐야 하기 때문입니다. 대신 아래 "변경 창의 규칙"의 셋째 줄이 테스트를 약하게 하는 변경을 드러내게 합니다.

## 변경 창을 여는 순서

1. 올리기 전에 내 변경이 보호 경로를 건드리는지 봅니다. `just verify-protected-paths`가 `origin/develop`과 견주어 알려 줍니다.
2. 건드린다면 PR의 제목에 변경 창임을 적고, 본문에 무엇을 왜 바꾸는지와 어떤 검토가 다시 필요한지 적습니다.
3. 초안인 동안에는 `protected-paths` 검사가 실패로 남습니다. 예상된 실패이고, 고칠 것이 아닙니다. 초안은 소유자에게 승인을 요청하지 않습니다.
4. 다른 검사가 모두 통과하면 검토 요청으로 바꿉니다. 그때부터 검사가 소유자의 승인을 기다리고, 소유자가 승인하면 통과합니다.
5. 승인은 소유자만 합니다. 작업을 맡은 쪽은 사람이든 AI 도구든 승인하지 않습니다. 승인을 대신하는 호출도, 검사 결과를 대신 올리는 일도 하지 않습니다.
6. 승인 뒤에 커밋을 더 올리면 승인을 다시 받아야 합니다.

`develop`을 `main`에 올리는 PR은 변경 창이 아닙니다. 그 안의 변경은 `develop`에 들어올 때 이미 판정받았습니다.

## 변경 창의 규칙

- 수동 접근성 재검토를 부르는 변경은 단계마다 한 번의 창에 모읍니다. Node를 올리는 일도 같은 창에 넣습니다.
- 창을 여는 PR은 무엇을 왜 바꾸는지, 어떤 검토가 다시 필요한지 적습니다.
- 검사를 느슨하게 하는 변경(테스트 삭제, skip 추가, 허용 목록 확대, 임계값 완화)은 그 한 가지를 PR의 제목에 드러냅니다.

## 이 규칙을 지키게 하는 것

경로 검사가 지킵니다. PR마다 바뀐 파일의 이름을 목록과 견주고, 보호 경로가 있으면 소유자의 승인 없이는 통과하지 않습니다. 검사는 기본 브랜치에 있는 판으로 돌기 때문에, PR이 검사나 목록을 고쳐도 그 PR을 판정하는 것은 고치기 전의 판입니다. 목록을 바꾼 것은 `main`에 올라간 뒤부터 적용됩니다.

이 검사가 막는 것은 실수와, 지침을 따르는 쪽의 변경입니다. 쓰기 권한을 가진 쪽이 일부러 검사 결과를 꾸며 올리는 것까지는 GitHub가 막아 주지 않습니다. 그 틈은 소유자가 병합하기 전에 보는 것으로 메웁니다. 자세한 것은 [docs/ops/branch-rules.md](../../docs/ops/branch-rules.md)의 "이 규칙이 막는 것과 막지 못하는 것"에 있습니다.

검사와 브랜치 규칙이 지금 켜져 있는지는 [docs/ai/STATE.md](../../docs/ai/STATE.md)에 적습니다. 켜지기 전까지는 리뷰가 지킵니다. 켜는 순서, 시험하는 법, 승인하는 화면은 [docs/ops/branch-rules.md](../../docs/ops/branch-rules.md)에 있습니다.
