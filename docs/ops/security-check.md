# 운영 보안 점검

저장소와 그 주변의 보안 상태를 항목별로 확인한 기록입니다. 0단계에 한 번 하고, 그 뒤로는 분기마다, 그리고 워크플로나 비밀이 늘어날 때 다시 합니다. 새로 점검하면 표의 날짜와 결과를 고치고, 달라진 항목은 아래 "기록"에 한 줄을 더합니다.

계정 쪽 항목(2단계 인증, 복구 코드, 결제 설정, 비밀의 목록)의 결과는 여기에 적지 않습니다. 계정의 상태는 공개할 내용이 아니므로 비공개 저장소의 점검 기록에 둡니다. 이 문서에는 무엇을 확인해야 하는지만 적습니다.

## 저장소에서 확인하는 것

| 항목 | 확인 방법 | 결과 | 확인한 날 |
| --- | --- | --- | --- |
| 이력에 비밀이 없는가 | `gitleaks detect --log-opts="--remotes" --redact` (모든 원격 브랜치) | 커밋 422개, 발견 0건 (gitleaks 8.16.0) | 2026-12-25 |
| 지금 파일에 내부 경로나 계정 이름이 없는가 | `git grep -nE "/Users/[a-z]"`과 계정 이름 검색 | `develop`에서 0건 | 2026-12-25 |
| GitHub의 비밀 검사 | 저장소 API의 `security_and_analysis` | secret scanning 켜짐, push protection 켜짐 | 2026-12-25 |
| 워크플로의 토큰 권한 | 워크플로 파일의 `permissions`, 실행 로그의 "GITHUB_TOKEN Permissions" | `verify.yml`: `contents: read`. 로그에 `Contents: read`, `Metadata: read`만 찍힘 | 2026-12-25 |
| 워크플로가 비밀을 읽는가 | 워크플로 파일에서 `secrets.` 검색 | `verify.yml`: 없음. `watch.yml`: 하트비트 주소 하나, `watch` 환경에서만 | 2026-12-25 |
| 포크의 코드가 권한을 얻는가 | `pull_request_target` 검색 | `protected-paths.yml` 하나만 씁니다. PR의 코드를 받지 않고 바뀐 파일의 이름만 읽으며, 토큰은 읽기 전용이고 비밀이 없습니다. 이 조건은 `ops/verify/check-protected-paths.test.mjs`가 검사합니다 | 2026-12-25 |
| 외부 액션의 고정 | 워크플로 파일의 `uses:` | 모두 커밋 해시. `git ls-remote --tags`로 태그와 대조함 | 2026-12-25 |
| 브랜치 규칙 | 저장소 API의 `rulesets` | 규칙 세트 하나가 켜져 있음(Active). `develop`과 `main`에 PR 필수, `verify-linux` 필수, 강제 push와 삭제 차단, 병합 커밋만. 건너뛸 수 있는 대상이 비어 있고 저장소의 정의(`docs/ops/rulesets/01-develop-main-base.json`)와 같음. 둘째 규칙 세트(경로 검사)는 아직 없음([branch-rules.md](branch-rules.md)) | 2027-01-01 |
| 필수 검사가 건너뛰어지거나 이름이 겹치지 않는가 | `node --test ops/verify/branch-rules.test.mjs` | 필수 검사 둘(`verify-linux`, `protected-paths`)은 조건 없이 돌거나 `always()`로 돌고, 같은 이름의 작업이 없음 | 2026-12-25 |
| 남아 있는 작업 브랜치 | 저장소 API의 `branches` | `develop`과 `main` 말고 작업 브랜치 4개. 병합이 끝난 것은 지움 | 2026-12-25 |
| 의존성 자동 갱신 | 저장소 API의 `security_and_analysis` | Dependabot security updates 꺼짐. 일부러 끈 상태입니다([verification.md](verification.md)의 "Node를 올리는 절차") | 2026-12-25 |

## 소유자의 화면에서만 확인되는 것

이 저장소에서 일하는 도구의 접근 경로는 아래 설정을 읽지 못합니다. 소유자가 화면에서 확인하고 결과를 비공개 기록에 적습니다.

| 항목 | 어디서 | 기대하는 상태 |
| --- | --- | --- |
| 워크플로 기본 권한 | 저장소 Settings → Actions → General → Workflow permissions | Read repository contents and packages permissions. "Allow GitHub Actions to create and approve pull requests"는 꺼짐 |
| 포크 PR의 워크플로 실행 승인 | 같은 화면의 Approval for running fork pull request workflows | 외부 기여자 전부에게 승인 요구 |
| 환경 `watch` | Settings → Environments | `main`만 쓸 수 있음. 비밀은 `WATCH_HEARTBEAT_URL` 하나 ([monitoring.md](monitoring.md)) |
| 환경 `change-window` | Settings → Environments | 승인자는 소유자. 비밀과 변수 없음. `main`만 쓸 수 있음 ([branch-rules.md](branch-rules.md)) |
| `pull_request_target`의 허용 범위 | Settings → Actions → Policies | `.github/workflows/protected-paths.yml` 한 파일에만 허용. 그 밖에는 막힘 |
| 규칙 세트 | Settings → Rules → Rulesets | 두 규칙 세트가 Active이고, 건너뛸 수 있는 대상이 비어 있음 |
| 쓰기 권한을 가진 계정과 앱 | Settings → Collaborators, 그리고 GitHub Apps | 모두 아는 것이고, 워크플로 쓰기 권한은 필요한 것에만 있음. 쓰기 권한이 있으면 검사 결과를 올릴 수 있기 때문입니다 ([branch-rules.md](branch-rules.md)) |
| 저장소 비밀과 변수 | Settings → Secrets and variables → Actions | 저장소 수준의 비밀은 없음 |
| Dependabot alerts | Settings → Advanced Security | 켜짐(알림만). 자동 PR은 꺼짐 |
| 배포 키, 웹훅, 협업자 | Settings → Deploy keys, Webhooks, Collaborators | 쓰지 않는 것이 없음 |
| 계정의 2단계 인증과 복구 코드 | GitHub, Cloudflare, Grafana, Slack, 하트비트 서비스, Apple 계정 | 모두 켜짐. 복구 코드는 암호 관리자에 있음 |
| 비밀의 목록 | 비공개 저장소 | 비밀마다 이름, 권한, 만료일, 쓰는 곳이 값 없이 적혀 있음 |

## 비밀을 두는 규칙

- AI 도구의 구독 토큰과 쓰는 만큼 과금되는 API 키는 어떤 저장소의 비밀에도 두지 않습니다.
- 그 밖의 비밀은 네 조건을 모두 채울 때만 둡니다. 권한이 그 일에 필요한 만큼만 좁습니다. 만료일이 있거나, 만료를 걸 수 없으면 분기마다 새로 발급합니다. `main`만 쓸 수 있는 환경이나 비공개 저장소에만 있어서 PR이 여는 워크플로가 읽지 못합니다. 비밀의 목록에 적혀 있습니다.
- 토큰과 비밀번호는 소유자가 만들어 직접 넣습니다. 저장소, 로그, 이슈, PR, AI 도구와의 대화에 남기지 않습니다.

## 기록

- 2026-12-25: 첫 점검. 이력을 다시 쓴 날이며, 다시 쓴 뒤의 이력을 훑었습니다.
