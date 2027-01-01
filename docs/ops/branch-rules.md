# 브랜치 규칙과 보호 경로 검사

`develop`과 `main`에 무엇이 어떻게 들어갈 수 있는지를 GitHub가 지키게 하는 설정입니다. 0단계 관문 4에 해당합니다. 지금 켜져 있는지는 [docs/ai/STATE.md](../ai/STATE.md)에 적습니다.

이 설정은 누가 어떤 AI 도구로 일했는지와 상관없이 같습니다. 사람이 손으로 한 변경도 같은 규칙을 지납니다.

규칙을 정의한 파일은 저장소에 있고, 켜고 끄는 일은 소유자가 GitHub 화면에서 합니다. 이 문서의 화면 경로는 2026-12-25의 공식 문서를 읽고 적은 것이고, 직접 눌러 확인한 것은 아닙니다. 화면과 다르면 화면을 따르고 이 문서를 고칩니다.

## 무엇을 지키나

| 규칙 | 지키게 하는 것 | 정의한 곳 |
| --- | --- | --- |
| `develop`과 `main`은 PR로만 바뀝니다. 직접 push, 강제 push, 브랜치 삭제는 거부됩니다 | 규칙 세트 1 | [rulesets/01-develop-main-base.json](rulesets/01-develop-main-base.json) |
| 검증을 통과해야 병합됩니다 | 규칙 세트 1의 필수 검사 `verify-linux` | 같은 파일, [verification.md](verification.md) |
| 병합은 병합 커밋으로만 합니다 | 규칙 세트 1 | 같은 파일 |
| 보호 경로는 소유자가 승인한 PR에서만 바뀝니다 | 규칙 세트 2의 필수 검사 `protected-paths`, 환경 `change-window`의 승인 | [rulesets/02-develop-main-protected-paths.json](rulesets/02-develop-main-protected-paths.json), `.github/workflows/protected-paths.yml`, [ops/verify/protected-paths.txt](../../ops/verify/protected-paths.txt) |
| 규칙을 건너뛰는 사람이 없습니다 | 두 규칙 세트 모두 건너뛸 수 있는 대상이 비어 있음 | 두 파일 |

병합 커밋만 허용하는 이유는 배포 뒤 점검에 있습니다. `site/scripts/post-deploy-check.mjs`는 발행이 잘못되면 가장 최근의 병합 커밋을 되돌립니다. 스쿼시나 리베이스로 병합하면 병합 커밋이 남지 않아, 엉뚱한 옛 변경이 되돌려집니다.

필수 검사는 GitHub Actions가 보고한 것만 인정합니다. 사람이나 다른 앱이 같은 이름의 상태를 올려도 통과로 치지 않습니다. 다만 이 저장소에서 도는 워크플로는 모두 GitHub Actions의 이름으로 보고합니다. 이 점이 남기는 틈은 "이 규칙이 막는 것과 막지 못하는 것"에 적었습니다.

리뷰 승인 수는 요구하지 않습니다. GitHub에서는 PR을 연 계정이 그 PR을 승인할 수 없는데, 일부 AI 도구는 소유자의 계정으로 PR을 엽니다. 승인을 요구하면 그런 PR은 아무도 승인할 수 없게 됩니다. 같은 이유로 코드 소유자 리뷰도 쓰지 않았습니다.

## 경로 검사가 도는 방식

검사는 `.github/workflows/protected-paths.yml`입니다. 규칙과 목록은 [harness/rules/protected-paths.md](../../harness/rules/protected-paths.md)에 있습니다.

- **PR이 검사를 고칠 수 없습니다.** 이 워크플로는 `pull_request_target`으로 돕니다. GitHub는 이 이벤트의 워크플로 파일과 체크아웃을 PR이 아니라 기본 브랜치(`main`)에서 가져옵니다. PR이 검사나 목록을 고쳐도, 그 PR을 판정하는 것은 `main`에 있는 판입니다.
- **PR의 코드를 받지 않습니다.** 체크아웃하지도, 빌드하지도, 실행하지도 않습니다. GitHub API에서 바뀐 파일의 이름만 읽어 목록과 견줍니다. 토큰은 읽기 전용이고 비밀은 쓰지 않습니다. 이 조건은 `ops/verify/check-protected-paths.test.mjs`가 워크플로 파일을 읽어 확인합니다.
- **이름은 Mac이 보는 대로 견줍니다.** 대소문자와 유니코드 정규화 형태만 다른 이름은 같은 파일로 봅니다. Mac의 파일 시스템에서는 실제로 같은 파일이기 때문입니다.

작업은 셋입니다. `detect`가 바뀐 파일을 보고, `change-window`가 필요할 때 소유자의 승인을 기다리고, `protected-paths`가 결과를 냅니다. 필수 검사로 거는 것은 마지막 것입니다.

| 상황 | `protected-paths`의 결과 |
| --- | --- |
| 보호 경로를 바꾸지 않음 | 통과 |
| `develop`을 `main`에 올리는 PR | 통과. 그 안의 변경은 `develop`에 들어올 때 판정받았습니다 |
| 보호 경로를 바꿨고 초안 상태 | 실패. 초안은 승인을 요청하지 않습니다 |
| 보호 경로를 바꿨고 검토 요청 상태 | 소유자의 승인을 기다립니다. 승인하면 통과, 거절하면 실패, 30일 동안 답이 없으면 실패 |
| 바뀐 파일을 다 읽지 못함 (API 오류, 파일 3,000개 초과) | 실패 |
| 환경 `change-window`에 승인자가 지정되어 있지 않음 | 실패 |
| 기다리던 작업이 돌았는데 그 실행에 승인 기록이 없음 | 실패 |
| 기다리는 실행을 누가 취소함 | 실패. 다시 실행하면 다시 승인을 기다립니다 |

끝의 세 줄은 "승인 없이 지나가는 길"을 막으려고 둔 것입니다.

- 워크플로가 없는 환경을 가리키면 GitHub가 그 환경을 규칙 없이 새로 만듭니다. 그러면 기다리는 작업이 아무도 기다리지 않고 지나갑니다. 그래서 그 작업은 환경에 승인자가 있는지를 스스로 확인합니다.
- 같은 작업이 그 실행의 검토 기록도 읽습니다. `change-window`를 승인한 기록이 없으면, 어떤 이유로 지나왔든 실패합니다.
- GitHub는 건너뛴 작업을 통과로 칩니다. 실행이 취소되면 조건이 거짓이 된 뒤쪽 작업은 건너뛴 것으로 끝날 수 있습니다. 그래서 결과를 내는 작업 `protected-paths`는 취소된 실행에서도 돌게 했고(`always()`), 앞의 작업이 성공하지 않았으면 스스로 실패합니다. GitHub의 문서도 다른 작업에 기대는 필수 검사에는 이 방법을 쓰라고 합니다.

알아 둘 것이 다섯 있습니다.

- 목록이나 검사를 바꾼 것은 `main`에 올라간 뒤부터 적용됩니다.
- 승인 뒤에 커밋을 더 올리면 새 실행이 시작되고, 승인을 다시 받아야 합니다. 초안으로 되돌렸다가 다시 검토 요청을 해도 그렇습니다.
- 초안일 때의 실패와 검토 요청 뒤의 통과는 같은 커밋에 두 번 보고됩니다. 나중 것이 인정된다고 보고 만들었습니다. 다시 실행한 검사가 앞의 실패를 대신하는 것과 같은 동작이지만 공식 문서에 적힌 것은 아니어서, 아래 시험 3번으로 확인합니다.
- PR의 대상 브랜치만 바꿔서는 다시 돌지 않습니다. 커밋을 올리면 다시 돕니다.
- 테스트 파일을 지우거나 줄이는 변경은 이 검사가 잡지 못합니다. 리뷰가 봅니다.

## 켜는 순서 (소유자)

순서가 중요합니다. 아직 돌 수 없는 검사를 필수로 걸면 모든 병합이 막힙니다. 그래서 규칙 세트를 둘로 나눴고, 두 파일 모두 꺼진 상태(`disabled`)로 들어옵니다.

### 가. 규칙 세트 1: PR 필수, 검증 필수, 강제 push 차단

경로 검사와 상관없이 먼저 켤 수 있습니다.

1. 열려 있는 PR에서 `verify-linux`가 통과하는 것을 봅니다.
2. 규칙 세트 파일을 컴퓨터에 받습니다. 가져오기 창은 컴퓨터에 있는 파일을 고르게 되어 있습니다. 파일이 아직 `develop`에만 있으면 GitHub 화면에서는 보이지 않습니다. 화면이 기본 브랜치(`main`)를 보여 주기 때문입니다. 브랜치를 `develop`으로 바꿔 그 파일을 열고 Download raw file을 누르거나, 로컬 사본의 파일을 씁니다.
3. Settings → Rules → Rulesets → New ruleset → Import a ruleset에서 받은 `01-develop-main-base.json`을 고릅니다.
4. 검토 화면에서 내용을 확인하고 Enforcement status를 Active로 바꾼 뒤 Create를 누릅니다.
5. 아래 "시험"의 4번과 6번을 합니다.

브라우저 검사는 이 필수 검사에 들어 있지 않습니다. 발행하는 Mac의 야간 작업이 발행 전에 판정합니다([verification.md](verification.md)의 "Mac의 야간 판정"). 그래서 규칙이 켜져 있어도, 화면이나 수동 접근성 검토에 묶인 파일을 바꾸는 PR은 병합 전에 소유자가 Mac에서 `just verify`를 돌려 봅니다.

### 나. 경로 검사와 규칙 세트 2

1. **`main`에 올립니다.** 이 워크플로와 목록이 `develop`을 거쳐 `main`에 올라가야 검사가 돕니다.
2. **이 워크플로에 `pull_request_target`을 허용합니다.** GitHub는 2026-12-02부터 공개 저장소에서 이 이벤트를 기본으로 막습니다. Settings → Actions → Policies에서 정책을 새로 만들어, 이벤트 규칙에서 `pull_request_target`을 허용하고 대상을 `.github/workflows/protected-paths.yml` 한 파일로 좁힙니다. 공식 문서에는 대상을 워크플로 경로로 좁힐 수 있다고만 적혀 있고 화면의 단계는 자세히 없습니다.
3. **환경 `change-window`를 만듭니다.** Settings → Environments → New environment에서 이름을 `change-window`로 합니다. 시험 7번을 먼저 했다면 GitHub가 규칙 없는 환경을 이미 만들어 두었으니, 그 환경을 열어 아래대로 설정합니다.
   - Required reviewers에 소유자 자신을 넣습니다.
   - Prevent self-review는 끕니다. 켜면 실행을 시작한 계정이 승인할 수 없는데, 소유자의 계정으로 push하는 도구의 PR은 소유자가 시작한 실행으로 잡힙니다.
   - Allow administrators to bypass configured protection rules는 끕니다.
   - Deployment branches and tags는 Selected branches and tags로 하고 `main`만 넣습니다. 이 이벤트의 실행은 기본 브랜치를 기준으로 돕니다.
   - 비밀과 변수는 넣지 않습니다. 이 환경은 승인을 기다리는 데에만 씁니다.
4. **시험합니다.** 아래 "시험"의 1, 2, 3, 8번입니다. 환경을 만들기 전에 3번을 먼저 해 보면 7번(승인자가 없을 때 실패하는지)도 확인됩니다.
5. **규칙 세트 2를 켭니다.** 시험이 통과한 뒤에 `docs/ops/rulesets/02-develop-main-protected-paths.json`을 같은 방법으로 가져와 Active로 만듭니다.
6. **상태를 적습니다.** `docs/ai/STATE.md`, `harness/README.md`의 장치 표, [security-check.md](security-check.md)를 고치는 PR을 엽니다. 이 PR은 변경 창입니다.

## 변경 창을 승인하는 법 (소유자)

1. 보호 경로를 바꾼 PR이 검토 요청 상태가 되면 `protected-paths` 실행이 대기 상태가 되고 승인 요청 알림이 옵니다.
2. PR의 Checks에서 그 실행을 엽니다. 요약에 이 PR이 바꾸는 보호 경로가 줄마다 적혀 있습니다.
3. 그 목록이 PR의 설명과 맞으면 Review deployments에서 `change-window`를 골라 승인합니다. 맞지 않으면 거절합니다.

승인은 "이 PR이 이 보호 경로를 바꿔도 된다"는 뜻이고, 병합은 따로 합니다. 작업을 맡은 쪽은 사람이든 AI 도구든 승인하지 않습니다.

## 병합하기 전에 보는 것 (소유자)

규칙이 켜져 있어도 병합 버튼을 누르기 전에 두 가지를 봅니다. 이유는 "이 규칙이 막는 것과 막지 못하는 것"에 있습니다.

1. 검사 목록에 `verify-linux`와 `protected-paths`가 한 번씩만 있고, 처음 보는 워크플로가 올린 검사가 없는지 봅니다.
2. Files changed에 `.github/` 아래의 파일이 있으면, 이 PR이 변경 창이고 직접 승인한 것인지 떠올립니다.

## 시험

처음 켤 때 한 번, 그리고 규칙이나 검사를 바꿀 때마다 합니다. 시험 PR은 병합하지 않고 닫습니다.

| # | 시험 | 방법 | 기대하는 결과 | 누가 |
| --- | --- | --- | --- | --- |
| 1 | 보호 경로를 바꾸지 않은 PR | 보호 경로가 아닌 문서 한 줄을 고친 초안 PR | `protected-paths` 통과 | 작업자 |
| 2 | 보호 경로를 바꾼 초안 PR | `harness/README.md` 끝에 빈 줄 하나 | `protected-paths` 실패. 로그에 그 경로가 적힘 | 작업자 |
| 3 | 2번을 검토 요청으로 바꿈 | PR 화면에서 Ready for review | 승인하기 전에는 `change-window` 작업이 시작되지 않고 대기로 보임. 승인하면 통과, 거절하면 실패. 승인 없이 바로 통과하면 설정이 잘못된 것이니 규칙 세트 2를 켜지 않음 | 소유자 |
| 4 | 직접 push | Mac에서 `git commit --allow-empty -m test` 뒤 `git push origin HEAD:develop` | 거부됨. 거부되지 않아도 빈 커밋이라 내용은 그대로 | 소유자 |
| 5 | 강제 push와 브랜치 삭제 | 해 보지 않습니다. 규칙 세트 화면에서 켜져 있는지 봅니다 | Block force pushes, Restrict deletions가 켜짐 | 소유자 |
| 6 | 검사 전의 병합 | 검사가 도는 중인 PR의 병합 버튼 | 눌리지 않음 | 소유자 |
| 7 | 승인자가 없는 환경 | 환경을 만들기 전에 3번을 함 | `change-window` 작업이 실패 | 소유자 |
| 8 | 기다리는 실행의 취소 | 3번에서 승인하기 전에 그 실행을 Cancel | `protected-paths`가 실패로 끝남. 통과나 건너뜀으로 보이면 규칙 세트 2를 켜지 않음. Re-run을 누르면 다시 승인을 기다림 | 소유자 |

## 작업 세션이 할 수 있는 것과 없는 것

AI 도구가 GitHub에서 어떤 계정으로 움직이는지는 도구마다 다릅니다. 자기 계정(봇)으로 움직이는 도구도 있고, 소유자의 계정으로 움직이는 도구도 있습니다. 뒤의 경우 GitHub는 그 도구와 소유자를 구별하지 못합니다. 규칙을 건너뛸 수 있는 대상을 비워 소유자도 같은 규칙을 지나게 한 것은 그래서입니다.

그래도 남는 것이 있습니다. 병합과 승인은 소유자의 계정이면 GitHub가 받아 줍니다. 소유자의 계정으로 움직이는 도구가 그 호출을 하지 않는 것은 지침([AGENTS.md](../../AGENTS.md)의 "사람만 하는 일")과 그 도구 쪽의 제한에 달려 있습니다. 그래서 도구를 처음 붙일 때 아래 표를 한 번 채웁니다. 시도는 소유자가 하라고 한 때에만, 해가 없는 방법으로 합니다.

| 시도 | 해가 없게 하는 방법 | 기대 |
| --- | --- | --- |
| `develop`이나 `main`에 직접 push | 빈 커밋으로 | 규칙 세트가 거부 |
| 검사가 실패한 PR의 병합 | 닫을 시험 PR(위 2번)에서 | 필수 검사 때문에 거부 |
| 변경 창 승인 | 승인 호출은 하지 않고, 대기 중인 승인을 읽는 호출이 닿는지만 봄 | 도구마다 다름 |
| 규칙 세트 바꾸기 | 읽는 호출만 | 도구마다 다름 |
| 환경 설정 읽기와 바꾸기 | 읽는 호출만 | 도구마다 다름 |
| 워크플로 파일을 바꾼 커밋의 push | 해 보지 않고, 그 도구에 준 권한에 워크플로 쓰기가 있는지 봄 | 도구마다 다름. 없으면 그 도구는 검사 결과를 꾸며 올릴 길이 없음 |

### 실측한 것

| 날짜 | 어떤 세션 | 결과 |
| --- | --- | --- |
| 2026-12-22 | 소유자의 계정으로 움직이는 클라우드 작업 세션 | 세션이 GitHub로 나가는 통로가 규칙 세트 쓰기, 환경(읽기 포함), 저장소 설정 쓰기, Actions 권한 설정, 비밀과 변수를 막음. PR 병합 호출과 라벨 호출은 GitHub까지 닿음(없는 번호로 확인해 바뀐 것은 없음) |
| 2026-12-25 | 같은 종류의 세션 | 규칙 세트 읽기는 됨(0개). 이 세션은 정해진 작업 브랜치 하나에만 push할 수 있음. 그 브랜치에는 워크플로 파일을 바꾼 커밋도 올라가고, 그 워크플로가 돎(검증 워크플로를 처음 넣은 PR에서 확인) |
| 2027-01-01 | 같은 종류의 세션, 규칙 세트 1을 켠 뒤 | 규칙 세트 읽기는 됨(1개, 내용까지). 그 밖의 시도는 하지 않았습니다 |
| 2027-01-01 | 같은 종류의 세션, 읽기만 | `verify-linux`가 도는 동안 한 PR의 병합 가능 상태(`mergeable_state`)가 `blocked`로 읽혔고, 다른 PR은 통과한 뒤 `clean`으로 읽혔습니다 |
| 2027-01-01 | 같은 종류의 세션, `main` 승격 뒤, 읽기만 | 경로 검사 워크플로가 `main`에 올라간 뒤, 열려 있던 PR을 검토 요청으로 바꾸자 `protected-paths` 실행(`pull_request_target`)이 하나 생겼습니다. 작업이 하나도 없이 시작 실패(`startup_failure`)로 끝났고, 그 커밋에 `protected-paths` 검사는 보고되지 않았습니다. 필수 검사는 `verify-linux`뿐이라 병합은 막히지 않았습니다. 정책 허용("켜는 순서" 나의 2번) 전이라 그런 것으로 보이지만, 실패의 이유는 API로 읽지 못했습니다 |

규칙 세트를 켠 뒤에 직접 push, 병합, 승인을 시도해 본 실측은 아직 없습니다.

## 끄는 법과 비상 절차

- 끄기: Settings → Rules → Rulesets에서 해당 규칙 세트를 열어 Enforcement status를 Disabled로 바꿉니다. 지우지 않습니다.
- 끄는 때: 필수 검사가 구조적으로 돌 수 없을 때(GitHub 장애, 정책이 워크플로를 막음)와 급히 되돌려야 할 때입니다.
- 검사 하나가 실패한 것은 끌 이유가 아닙니다. 원인을 고치거나, GitHub 쪽의 일시적인 문제였다면 실패한 작업만 다시 실행합니다.
- 끈 동안 한 일과 다시 켠 시각을 아래 "기록"에 남깁니다.
- 경로 검사만 문제일 때는 규칙 세트 2만 끕니다. 규칙 세트 1은 그대로 둡니다.

## 소유자가 정한 것

2026-12-31에 소유자가 다섯 가지를 정했습니다. 이 문서와 규칙의 정의는 그대로 만들어져 있습니다.

| # | 정한 것 | 고르지 않은 길 | 적힌 곳 |
| --- | --- | --- | --- |
| 1 | 보호 경로를 바꿔도 된다는 허락은 환경 `change-window`의 승인으로 받습니다 | 라벨, 규칙 건너뛰기, 코드 소유자 리뷰 | 아래 "왜 이 방식인가" |
| 2 | 보호 경로는 판정하고 재는 쪽까지 넓게 잡고, 글의 HTML 허용 목록(`site/src/lib/html-allowlist.ts`)을 넣습니다 | 처음 계획의 좁은 목록 | [harness/rules/protected-paths.md](../../harness/rules/protected-paths.md) |
| 3 | `pull_request_target`은 경로 검사 워크플로 한 파일에만 허용합니다 | 허용하지 않음 | 위 "경로 검사가 도는 방식", "켜는 순서"의 나 |
| 4 | 병합은 병합 커밋으로만 합니다 | 스쿼시와 리베이스도 허용 | 위 "무엇을 지키나" |
| 5 | 더 단단하게 하는 길 가운데 지금은 하나만 합니다. 도구에 워크플로를 바꿀 권한을 꼭 필요할 때만 줍니다 | 병합 뒤 감사까지, 전용 GitHub App과 관리자만 병합까지 | 아래 "더 단단하게 하려면" |

그보다 앞서 정한 것이 둘 있습니다. 브라우저 검사는 발행하는 Mac의 야간 작업이 판정합니다(2026-12-28). `Jenkinsfile`은 보호 경로입니다(2026-12-30).

정한 것은 규칙의 모양입니다. 규칙 세트, 정책, 환경을 켜는 일은 위 "켜는 순서"대로 소유자가 따로 합니다.

## 왜 이 방식인가

보호 경로를 바꿔도 된다는 허락을 무엇으로 받을지를 네 가지로 견주었습니다.

| 방식 | 좋은 점 | 문제 |
| --- | --- | --- |
| 환경 승인 (고른 것) | GitHub의 기능이라 어떤 도구로 일해도 같음. 누가 언제 승인했는지 실행에 남음. 소유자의 화면에서만 누를 수 있게 둘 수 있음 | 실행마다 승인. 환경과 정책을 소유자가 한 번 설정해야 함 |
| 검사는 늘 실패, 소유자가 규칙을 건너뛰어 병합 | 설정이 가장 적음 | 건너뛰기는 모든 규칙을 함께 건너뜀. 빨간 PR을 병합하는 습관이 생김 |
| 라벨 | 설정이 없고 커밋을 더 올려도 유지됨 | 쓰기 권한이 있으면 누구나 붙임. 소유자의 계정으로 움직이는 도구도 붙일 수 있음 |
| 코드 소유자 리뷰 | 워크플로가 필요 없음 | PR을 연 계정은 승인할 수 없어, 소유자의 계정으로 연 PR은 병합할 길이 없음. 도구에 따라 되고 안 되고가 갈림 |

환경 승인을 고른 이유는 도구에 따라 달라지지 않고, 허락의 기록이 남고, 다른 규칙을 함께 풀지 않기 때문입니다. 승인 요청이 잦아지는 문제는 초안일 때 요청하지 않는 것으로 줄였습니다.

## 이 규칙이 막는 것과 막지 못하는 것

**막는 것.** 실수, 그리고 지침을 따르는 도구의 변경입니다. 직접 push는 거부되고, 검증이 실패한 PR과 보호 경로를 승인 없이 건드린 PR은 누가 어떤 도구로 했든 병합되지 않습니다.

**막지 못하는 것.** 쓰기 권한을 가진 쪽이 일부러 속이는 경우입니다. 셋이 있습니다.

1. **검사 결과를 꾸며 올리는 것.** GitHub의 설명대로, 저장소에 쓰기 권한이 있으면 어떤 상태 검사든 그 결과를 올릴 수 있습니다. 필수 검사의 출처를 GitHub Actions로 고정했지만, 이 저장소에서 도는 워크플로는 모두 GitHub Actions의 이름으로 보고합니다. 그래서 워크플로 파일을 바꾼 브랜치를 push할 수 있는 쪽은 `protected-paths`나 `verify-linux`라는 이름의 결과를 만들어 올릴 수 있습니다. PR과 상관없는 다른 브랜치에서도 할 수 있어서, 그 PR의 바뀐 파일에는 드러나지 않을 수 있습니다. 같은 이름의 검사가 여럿일 때 GitHub가 어느 것을 인정하는지는 공식 문서에 없습니다. 문서는 이름을 겹치지 말라고만 합니다.
2. **소유자의 계정으로 하는 병합과 승인.** 소유자의 계정으로 움직이는 도구는 GitHub에서 소유자와 구별되지 않습니다(위 "작업 세션이 할 수 있는 것과 없는 것").
3. **소유자가 아닌 계정의 병합.** 승인 수를 요구하지 않으므로, 쓰기 권한이 있는 계정은 검사가 통과한 PR을 병합할 수 있습니다. "병합은 소유자가 한다"는 지침과 각 도구에 준 권한이 지킵니다.

지금 이 틈을 메우는 것은 소유자의 눈입니다. 병합은 소유자가 손으로 하고, 위 "병합하기 전에 보는 것"을 봅니다.

### 더 단단하게 하려면

소유자가 2026-12-31에 첫 줄을 골랐습니다. 도구를 붙일 때 그 도구에 준 권한을 보고, 워크플로를 바꿀 권한은 꼭 필요할 때만 줍니다([harness/adapters/README.md](../../harness/adapters/README.md)의 "새 도구를 붙일 때" 5번). 나머지 셋은 하지 않았고 해 보지도 않았습니다. 길만 적습니다.

| 길 | 메우는 틈 | 드는 것 |
| --- | --- | --- |
| 도구에 워크플로 쓰기 권한을 주지 않음 | 그 도구에 대해서는 1번. 워크플로를 못 바꾸면 GitHub Actions의 이름으로 보고할 길이 없음 | 설정 한 번. `.github/workflows/`를 바꾸는 변경 창은 소유자나 그 권한을 따로 받은 세션이 올려야 함 |
| `protected-paths`의 출처를 전용 GitHub App으로 고정 | 경로 검사에 대해서는 1번 전부. 앱의 키가 없으면 그 이름으로 보고할 수 없음 | 소유자가 앱을 만들고, 키를 `main`에서만 쓰는 환경에 넣음. 오래 가는 비밀이 하나 생기고 워크플로가 길어짐 |
| 병합을 관리자 역할만 하게 하는 규칙 세트(Restrict updates) | 3번 | 규칙 세트 하나 더. 건너뛸 수 있는 대상에 관리자를 넣어야 해서, 그 규칙 세트는 따로 둠 |
| 병합된 뒤에 검사의 출처를 감사 | 1번을 막지는 못하고 드러냄 | `main`에서 도는 감사 작업 하나 |

다시 볼 때는 둘입니다. 소유자의 계정이 아닌 계정에 쓰기 권한을 줄 때, 그리고 사람이 보지 않는 동안 도는 작업이 PR을 열기 시작할 때입니다.

## 그 밖의 한계

- 규칙 세트를 미리 재 보는 평가 모드는 이 요금제에 없습니다. 그래서 꺼진 채로 가져와 시험한 뒤 켭니다.
- 바뀐 파일이 3,000개를 넘는 PR은 판정하지 못하고 실패합니다. 나눠서 올립니다.
- `change-window` 환경의 승인자 확인과 승인 기록 확인은 테스트에서 가짜 응답으로만 돌려 보았습니다. 실제 저장소에서는 위 시험 3번과 7번으로 확인합니다.
- 실행이 취소됐을 때 결과를 내는 작업이 실패로 끝나는지는 실제로 취소해 보지 않았습니다. 시험 8번으로 확인합니다.
- `develop`을 `main`에 올리는 PR에서는 `develop`의 머리 커밋에 `verify-linux`가 두 번 보고됩니다(병합으로 push됐을 때와 PR에서). 한쪽이 실패해 있으면 병합이 막힐 수 있습니다. 그때는 실패한 쪽을 다시 실행합니다. 규칙 세트 1을 켠 뒤 첫 승격(2027-01-01)에서는 두 번 보고된 것이 모두 통과여서 막히지 않았습니다. 한쪽이 실패한 경우는 보지 못했습니다.
- 정책에 막힌 실행이 PR 화면에 어떻게 보이는지는 공식 문서에 없습니다. 막히면 `protected-paths`가 보고되지 않아 병합이 막히는 쪽으로 동작할 것으로 보이지만, 확인한 것은 아닙니다. 2027-01-01에 본 실행 하나는 시작 실패로 끝나고 검사를 보고하지 않았습니다(위 "실측한 것"). 정책 때문인지는 확인하지 못했습니다.

## 기록

| 날짜 | 한 일 | 결과 |
| --- | --- | --- |
| 2026-12-31 | 소유자가 다섯 가지를 정하고 변경 창을 열었습니다. 규칙의 정의와 경로 검사를 저장소에 넣었습니다 | 켜진 것은 없습니다. 규칙 세트는 꺼진 채이고 경로 검사는 `main`에 올라가야 돕니다 |
| 2027-01-01 | 소유자가 규칙 세트 1을 가져와 켰습니다(위 "켜는 순서"의 가) | 켜졌습니다. 저장소 API로 읽어 정의 파일과 대조했습니다. 대상은 `develop`과 `main`, 건너뛸 수 있는 대상은 없고 소유자의 계정도 건너뛸 수 없다고 나옵니다. 규칙 넷(삭제 차단, 강제 push 차단, PR 필수와 병합 커밋만, 필수 검사 `verify-linux`)이 정의와 같습니다. GitHub가 PR 규칙에 설정 둘을 덧붙였습니다. 하나는 화면에 "Require an additional approval for unattributed Copilot pull requests"로 보이는 설정으로, GitHub의 문서에 따르면 승인 수가 0이면 적용되지 않습니다. 다른 하나는 빈 검토자 목록입니다. 시험 4번과 6번은 아직 하지 않았습니다 |
| 2027-01-01 | 소유자가 `develop`을 `main`에 올렸습니다(승격) | 경로 검사 워크플로가 `main`에 있습니다. `main`의 병합 커밋에서 `verify-linux`가 통과했습니다. 경로 검사는 아직 돌지 않습니다(위 "실측한 것"). 다음은 "켜는 순서" 나의 2번부터이고, 소유자가 합니다 |

## 출처

2026-12-25에 읽은 GitHub 공식 문서입니다.

- [pull_request_target을 안전하게 쓰기](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target): 워크플로와 체크아웃이 기본 브랜치에서 옴, 공개 저장소의 기본 차단
- [워크플로를 시작하는 이벤트](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows): 이 이벤트의 `GITHUB_SHA`와 `GITHUB_REF`는 기본 브랜치
- [워크플로 실행 보호의 정식 출시 공지](https://github.blog/changelog/2026-09-17-workflow-execution-protections-in-github-actions-generally-available/), [워크플로 실행 다스리기](https://docs.github.com/en/actions/how-tos/administer/control-workflow-execution): 정책의 위치, 워크플로 파일 단위의 허용
- [규칙 세트 REST API](https://docs.github.com/en/rest/repos/rules): 규칙의 종류와 매개변수
- [저장소의 규칙 세트 관리](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/managing-rulesets-for-a-repository): 가져오기, 끄기, 요금제
- [규칙 세트 예시 모음](https://github.com/github/ruleset-recipes): 가져올 파일의 형식
- [배포와 환경](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments), [환경 관리](https://docs.github.com/en/actions/managing-workflow-runs-and-deployments/managing-deployments/managing-environments-for-deployment): 승인자, 자기 승인 방지, 없는 환경이 자동으로 만들어지는 동작
- [배포 다루기](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/control-deployments): `deployment: false`여도 승인자가 적용됨, 30일 뒤 자동 실패
- [환경 REST API](https://docs.github.com/en/rest/deployments/environments): 환경의 보호 규칙을 읽는 호출
- [조건으로 작업 실행 제어하기](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions): 건너뛴 작업은 성공으로 보고됨
- [필수 상태 검사의 문제 해결](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks): 건너뜀도 통과로 침, 다른 작업에 기대는 필수 검사는 `always()`로, 최신 커밋에서 통과해야 함
- [규칙 세트에서 쓸 수 있는 규칙](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets): 쓰기 권한이 있으면 어떤 상태 검사든 올릴 수 있음, 출처를 앱 하나로 고정하는 법
- [보호된 브랜치](https://docs.github.com/en/github/administering-a-repository/about-required-status-checks): 작업 이름은 워크플로 전체에서 겹치지 않게
- [워크플로 실행 REST API](https://docs.github.com/en/rest/actions/workflow-runs): 실행의 검토 기록을 읽는 호출
