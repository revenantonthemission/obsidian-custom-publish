# 검증과 병합 판정

`develop`과 `main`에 들어가는 변경이 "검증됐다"는 말의 뜻을 한 곳에 적습니다. 사람, AI 도구, CI가 모두 같은 명령을 씁니다. 특정 도구나 모델에 기대지 않습니다.

## 한 줄 요약

- 검증의 정의는 `Justfile`의 `verify` 계열 레시피입니다.
- PR의 판정은 GitHub Actions의 `verify` 워크플로(`verify-linux`)가 내립니다. 브라우저가 필요 없는 전부와 링크 검사입니다. 워크플로는 러너를 준비하고 레시피를 부를 뿐, 검사 내용을 따로 갖지 않습니다.
- 브라우저 검사는 발행하는 Mac의 야간 작업이 발행 전에 판정합니다. 전체 레시피(`just verify`)를 부릅니다. 소유자가 브라우저 검사의 판정 자리를 GitHub의 macOS 러너에서 이쪽으로 옮기기로 정했고(2026-12-28), 야간 작업이 Jenkins에서 끝까지 통과한 뒤 2026-12-30의 변경 창에서 Actions의 macOS 작업을 뺐습니다. [Mac의 야간 판정](#mac의-야간-판정)에 있습니다.
- 그래서 브라우저 검사를 깨뜨리는 변경은 PR에서 드러나지 않고, 병합한 날 밤의 발행이 멈추는 것으로 드러납니다.
- Node는 `.node-version`에 적힌 버전과 정확히 같아야 합니다.

## 레시피

| 명령 | 판정하는 것 | 도는 곳 |
| --- | --- | --- |
| `just verify-node` | 실행 중인 Node가 `.node-version`과 같은지 | 어디서나 |
| `just verify-install` | (검사 아님) 사이트 의존성을 잠금 파일대로 새로 설치 | 새 클론, CI |
| `just verify-harness` | 작업 지침이 어떤 AI 도구에서도 같게 읽히는지: `AGENTS.md` 한 벌, 도구 전용 파일은 불러오는 한 줄뿐, 도구 전용 설정과 하위 지침 파일 없음, 지침에 도구나 모델 이름 없음 ([harness/README.md](../../harness/README.md)) | 어디서나 |
| `just verify-fast` | 위의 지침 검사, 운영 스크립트(`ops/verify/`, `ops/watch/`)의 테스트, Rust 테스트, 픽스처 볼트 전처리, 단위 테스트, 속성 테스트, 사이트 빌드. 브라우저 없음 | Linux, macOS |
| `just verify-content` | 빌드 결과의 내부 링크가 모두 실제 파일로 이어지는지 | Linux, macOS |
| `just verify` | 위 전부에 더해 교차 단위 no-JS 검사와 E2E 묶음 | macOS (Mac의 야간 작업, Mac의 터미널) |
| `just verify-hig` | HIG 브라우저 검사 묶음 (약 1,350개, 20분쯤) | Mac (판정에는 아직 안 들어감) |

`just verify`가 검증의 전체입니다. `just verify-fast`는 그 가운데 브라우저가 필요 없는 부분입니다. PR에서는 Actions가 `just verify-fast`와 `just verify-content`를 판정하고, 나머지(교차 단위 검사, E2E 묶음, 그 마지막 단계인 수동 접근성 검토 기록의 대조)는 Mac의 야간 작업이 발행 전에 판정합니다.

단위 테스트에는 옵시디언 문법 계약의 판정이 들어 있습니다. 시험 글(`fixtures/vault/Syntax/`)을 실제 전처리기로 발행하고 사이트의 렌더러로 그려, 문법마다 Obsidian과 같게 나오는지 봅니다. 숨긴 글(주석)이 어느 산출물에도 실리지 않는지, 전처리기와 사이트의 렌더러가 코드를 같게 읽는지도 여기서 봅니다. 이 검사들은 먼저 빌드해 둔 전처리기(`preprocessor/target/release/obsidian-press`)를 쓰고, 없으면 실패합니다. 표와 일하는 법은 [docs/authoring/obsidian-syntax.md](../authoring/obsidian-syntax.md)에 있습니다.

### 레시피가 덮어쓰는 것

모든 레시피는 픽스처 볼트(`fixtures/vault/`)만 읽습니다. 실제 볼트는 읽지 않고, 발행일을 써 넣지도 않고, 배포하지도 않습니다. 다만 생성물은 덮어씁니다.

- `content/`
- `site/public/` 아래의 `search-index.json`, `graph.json`, `previews.json`, `nav-tree.json`, `assets/`
- `site/dist/` (E2E는 자기 빌드로 한 번 더 덮어씁니다)

실제 글로 만든 `site/dist/`가 필요하면 검증 뒤에 다시 빌드합니다. 운영 웹 루트는 건드리지 않습니다.

### 명령이 `Justfile`에 있는 이유

`site/package.json`은 수동 접근성 검토 기록에 묶인 파일입니다. 한 글자만 바꿔도 검토 기록의 지문이 달라져 `test:e2e`가 실패합니다. 묶인 파일의 목록은 `site/scripts/profile/accessibility-review-contract.mjs`에 있습니다. 새 명령은 그 밖에 둡니다.

## GitHub Actions 판정

워크플로: `.github/workflows/verify.yml`

| 작업 | 러너 | 하는 일 |
| --- | --- | --- |
| `verify-linux` | `ubuntu-24.04` | `just verify-fast`, `just verify-content` |

- `develop`이나 `main`을 대상으로 한 PR, 두 브랜치로의 push, 수동 실행에서 돕니다.
- 경로 필터가 없습니다. 문서만 바꾼 PR에서도 돕니다. 건너뛴 검사는 필수 검사로 걸 수 없기 때문입니다.
- 전에는 `verify-macos`(`macos-26`, `just verify --trace off`)도 있었습니다. 2026-12-30의 변경 창에서 뺐습니다. 그 작업의 기록은 [실측 기록](#실측-기록)에 남아 있습니다.

### 브라우저 검사가 여기서 돌지 않는 이유

- E2E 묶음은 macOS에서만 시작됩니다. Linux에서는 테스트 본문에 들어가기 전에, 저장소의 프로세스 감시가 브라우저 프로세스 그룹을 놓쳐 `STARTUP_TEARDOWN_FAILED`로 끝납니다(2026-12-22 실측). 그래서 `verify-linux`로 옮길 수 없습니다.
- GitHub의 macOS 러너는 배정을 믿을 수 없었습니다. 열 번에 네 번 러너를 받지 못했습니다([실측 기록](#2026-12-28-나흘-동안의-러너-배정)).
- 그래서 브라우저 검사는 [Mac의 야간 작업](#mac의-야간-판정)이 판정합니다.
- 링크 검사는 Linux에서 뜻이 더 큽니다. macOS의 파일 시스템은 한글 이름의 NFC와 NFD를 같은 파일로 찾아 주기 때문에, 이름이 어긋난 링크가 macOS에서는 드러나지 않습니다. Linux는 이름을 바이트로 비교합니다. 이 검사는 `verify-linux`에 남아 있습니다.

### PR에서 판정되지 않는 것

`verify-macos`를 빼면서 PR에서 돌지 않게 된 검사입니다. 모두 야간 작업의 Verify 단계에서 발행 전에 돕니다.

| 검사 | 깨뜨린 변경이 병합되면 |
| --- | --- |
| 교차 단위 no-JS 검사 (16건) | 그날 밤의 발행이 멈춤 |
| E2E 묶음 (세 브라우저) | 같음 |
| 수동 접근성 검토 기록의 대조 (E2E의 마지막 단계) | 같음. 묶인 파일이나 도구 버전을 검토 기록 없이 바꾼 변경이 PR의 판정을 통과함 |
| macOS에서의 Rust 테스트, 단위 테스트, 빌드 | 같음. Linux에서는 통과하고 macOS에서만 실패하는 결함이 여기에 듭니다([나흘의 기록](#2026-12-28-나흘-동안의-러너-배정)에 한 번: 대소문자만 다른 폴더 이름을 만든 Rust 테스트) |

미리 볼 길은 하나입니다. 소유자가 병합 전에 Mac에서 `just verify`를 돌립니다([Mac에서 직접 돌리기](#mac에서-직접-돌리기)). 묶인 파일을 바꾸는 변경 창과 Node나 Playwright를 올리는 변경 창에서는 이것을 병합 전에 꼭 합니다. 화면, 스타일, 사이트 스크립트를 크게 바꾼 PR에서는 권합니다.

### 보안

이 워크플로는 PR의 코드를 실행합니다. 포크에서 온 코드도 같습니다. 그래서 아래를 지킵니다.

- 토큰은 읽기 전용입니다(`permissions: contents: read`). 체크아웃 뒤 자격 증명을 남기지 않습니다(`persist-credentials: false`).
- 어떤 작업도 비밀을 읽지 않습니다. 이 워크플로에 비밀을 쓰는 단계를 더하지 않습니다.
- `pull_request`만 씁니다. `pull_request_target`은 쓰지 않습니다.
- 외부 액션은 커밋 해시로 고정하고 릴리스 이름을 주석으로 적습니다.
- 공개 저장소의 Actions 로그는 누구나 읽습니다. 로그에 비밀이나 내부 경로를 찍지 않습니다.

액션의 고정값을 올릴 때는 태그가 가리키는 커밋을 직접 확인합니다.

```sh
git ls-remote --tags https://github.com/actions/checkout | tail
git ls-remote --tags https://github.com/actions/setup-node | tail
```

`^{}`가 붙은 줄이 있으면 그 줄의 해시가 커밋입니다.

## Mac의 야간 판정

발행하는 Mac의 Jenkins는 매일 5시대에 `develop`을 발행합니다. 2026-12-31까지는 0시대였습니다. 그 Mac이 0시대에 다른 일에 쓰여 검증이 시간 제한에 걸렸기 때문에 소유자가 옮겼습니다([기록](#2026-12-31-예약-실행은-시간-초과로-멈춤)). 그 작업(`Jenkinsfile`)의 Verify 단계가 `just verify --trace off`를 부릅니다. 전에 Actions의 `verify-macos`가 부르던 것과 같은 레시피입니다. 검사 내용을 `Jenkinsfile`에 따로 적지 않습니다. `Jenkinsfile`은 보호 경로입니다(2026-12-30, [harness/rules/protected-paths.md](../../harness/rules/protected-paths.md)). 변경 창에서만 바꿉니다.

### 왜 여기서 돌리나

소유자가 2026-12-28에 정했습니다. 브라우저 검사(교차 단위 검사와 E2E 묶음)는 GitHub의 macOS 러너 대신 Mac의 야간 작업이 발행 전에 돌립니다.

- GitHub의 macOS 러너는 배정을 믿을 수 없었습니다. 나흘 동안 macOS 작업 35번 가운데 14번이 러너를 받지 못해 15분 뒤에 취소됐습니다([실측 기록](#2026-12-28-나흘-동안의-러너-배정)). 같은 기간 Linux 작업은 모두 2~3초 안에 러너를 받았습니다.
- E2E 묶음은 Linux에서 시작되지 않습니다([브라우저 검사가 여기서 돌지 않는 이유](#브라우저-검사가-여기서-돌지-않는-이유)). 그래서 Linux 작업으로 옮길 수 없습니다.
- Mac에 GitHub의 자체 호스팅 러너를 붙이지 않습니다. 공개 저장소에서는 포크의 PR이 그 기계에서 코드를 돌릴 수 있어 GitHub 문서도 쓰지 말라고 권합니다. 이 Mac에는 볼트와 터널 인증 파일이 있습니다.
- PR마다 Mac에서 돌리지 않습니다. 같은 이유입니다. 소유자가 검토해 병합한 코드만 이 Mac에서 돕니다.

### 달라지는 것

| 무엇 | 전 | 후 |
| --- | --- | --- |
| 브라우저 검사의 결과가 나오는 때 | PR에서, 병합 전 | 병합한 날 밤, 발행 전 |
| 브라우저 검사가 실패하면 | PR의 검사가 실패로 보임 | 그날 밤의 발행이 멈춤. 사이트는 앞의 발행 그대로 |
| PR에서 판정하는 것 | `verify-linux`와 `verify-macos` | `verify-linux`(브라우저가 필요 없는 전부와 링크 검사) |
| 야간 작업의 Verify 단계 | Rust, 단위, 속성 테스트 | `just verify` 전체 |

브라우저 검사를 깨뜨리는 변경이 병합되면 `develop`은 그날 밤 발행되지 않습니다. 화면, 스타일, 사이트 스크립트를 크게 바꾼 PR은 병합 전에 소유자가 Mac에서 `just verify`를 한 번 돌려 볼 수 있습니다([Mac에서 직접 돌리기](#mac에서-직접-돌리기)). PR에서 돌지 않게 된 검사의 목록은 [PR에서 판정되지 않는 것](#pr에서-판정되지-않는-것)에 있습니다.

### 실패하면

Verify 단계가 실패하면 Preprocess, Build Site, Deploy 단계가 돌지 않습니다. 볼트를 읽기 전이라 날짜도 쓰이지 않습니다. 알게 되는 길과 볼 곳은 [monitoring.md](monitoring.md)의 "발행이 검증 때문에 멈췄을 때"에 있습니다.

Verify 단계에는 45분의 시간 제한이 있습니다. GitHub의 macOS 러너에서 같은 레시피는 9~17분에, 이 Mac의 터미널에서는 1~3분대에 끝났습니다. Jenkins에서는 작업 전체(받기, 설치, 검증, 전처리, 빌드까지)가 6분 안에 끝났습니다([기록](#2026-12-30-jenkins에서-끝까지-통과)). 브라우저가 멈춰도 그 밤의 작업과 뒤에 줄 선 작업이 끝없이 기다리지 않게 하려는 것입니다. 시간 제한으로 끝난 실행은 Jenkins에서 "중단됨"으로 보입니다.

### 검증이 남기는 것과 발행

검증과 발행이 한 작업 폴더에서 돕니다. 검증은 픽스처 볼트만 읽고 볼트에 아무것도 쓰지 않지만, [생성물을 덮어씁니다](#레시피가-덮어쓰는-것). 브라우저 검사는 여기에 더해 자기가 쓸 시험용 글 하나(`content/meta/fixture-e2e-post.json`, `content/posts/fixture-e2e-post.md`)를 `content/`에 써 넣고 지우지 않습니다. 2026-12-28에 Linux 컨테이너에서 E2E 묶음을 걸어 본 뒤(브라우저가 없어 브라우저를 띄우는 데서 멈췄고, 시험용 글은 그 전에 쓰였습니다) 바로 사이트를 빌드해 보니 그 글이 `/posts/fixture-e2e-post/`로 빌드에 들어갔습니다. 40쪽이 41쪽이 됐습니다.

이 글이 발행되지 않게 하는 것은 셋입니다.

| 장치 | 어디 | 지키는 테스트 |
| --- | --- | --- |
| 순서. 시험용 내용을 쓰는 단계는 모두 실제 전처리보다 앞에 있고, 실제 전처리는 사이트 빌드보다 앞에 있음 | `Jenkinsfile`의 단계 순서 | `site/tests/unit/nightly-verify-order.test.ts` |
| 실제 전처리가 쓰기 전에 `content/`의 관리 폴더(`posts`, `meta`, `assets`, `pages`)와 `manifest.json`을 모두 지움 | `preprocessor/src/output.rs` | 같은 테스트(시험용 글을 심어 둔 폴더에 실제 실행 파일을 돌림), `preprocessor/tests/publication_output.rs` |
| `manifest.json`에 없는 글이 `meta/`에 있으면 사이트 빌드가 `WR001`로 멈춤 | `site/src/lib/data.ts` | `site/tests/unit/content-data.test.ts` |

`site/public/`의 JSON 네 개와 `assets/`는 실제 전처리 뒤에 그날의 것으로 덮어쓰고(`assets/`는 남는 파일 없이 맞춤), `site/dist/`는 Build Site가 다시 만듭니다. 그래서 `Jenkinsfile`에서 Verify 단계를 Preprocess 뒤로 옮기거나, Preprocess 뒤에 픽스처를 쓰는 단계를 더하면 안 됩니다. 위 테스트가 실패합니다.

### 작업 폴더에 남는 것과 검사

검증은 Jenkins의 작업 폴더에서 돕니다. 그 폴더는 실행 사이에 지워지지 않고, 저장소에 없는 것이 들어 있습니다. 야간 작업은 cargo 홈을 작업 폴더 안의 `.cargo/`에 둡니다(`Jenkinsfile`의 `CARGO_HOME`). 거기에는 의존성의 소스가 풀려 있습니다.

작업 지침 검사(`just verify-harness`)는 git이 추적하는 파일과 추가할 파일을 모두 봅니다. 그래서 야간 작업이 작업 폴더에 두는 것은 git이 무시해야 합니다(`.gitignore`). 무시하지 않으면 의존성이 제 소스에 넣어 둔 파일이 이 저장소의 파일로 읽힙니다. 첫 밤에 그렇게 멈췄습니다([기록](#2026-12-30-야간-작업의-첫-밤)).

`site/tests/unit/nightly-verify-order.test.ts`가 `Jenkinsfile`이 작업 폴더에 두는 폴더를 git이 무시하는지 봅니다. 작업 폴더에 새 폴더를 두게 `Jenkinsfile`을 고치면 `.gitignore`에도 넣습니다.

### Mac에 있어야 하는 것

- Jenkins의 PATH에 `just`와 `.node-version`과 같은 Node. `just verify`는 Node가 다르면 첫 줄에서 멈춥니다. 견본 plist(`ops/mac/launchd/homebrew.mxcl.jenkins.plist`)의 PATH가 그렇게 잡습니다.
- Playwright의 브라우저. Install 단계가 `npx playwright install`로 받습니다. 잠금 파일이 고정한 버전의 것을 처음 한 번 받고, 그 뒤에는 아무것도 하지 않습니다.
- 다이어그램을 그릴 Chrome과 `mmdc`. 전부터 같습니다. `mmdc`는 Node 버전마다 따로 깔리는 전역 패키지라서, Node를 올리면 새 Node 아래에도 있어야 합니다(`mac-mini-restore.md`의 "Node를 올릴 때").
- Playwright의 브라우저 빌드가 이 Mac의 운영체제에서 열려야 합니다. macOS를 올리기 전에 Playwright가 그 버전을 지원하는지 봅니다([2026-12-29의 기록](#2026-12-29-macos-27과-도구를-올린-변경-창)).

교차 단위 검사는 포트 4326에, E2E는 그때그때 고른 포트에 서버를 띄웁니다. 블로그(8080)와 Jenkins(8081)와 겹치지 않습니다. 교차 단위 검사는 4326에 이미 떠 있는 서버가 있으면 그것을 씁니다. 중단된 실행이 서버를 남겼다면 다음 실행이 옛 빌드를 볼 수 있으니, 중단된 뒤에는 `lsof -nP -iTCP:4326 -sTCP:LISTEN`으로 남은 것이 없는지 봅니다.

### 옮기는 순서

1. (됨, 2026-12-29) 소유자가 Mac의 새로 받은 사본에서 `just verify`가 끝까지 통과하는 것을 봤습니다. 처음에는 macOS 27에서 Firefox가 열리지 않아 멈췄고, 변경 창에서 Playwright를 올린 뒤에 통과했습니다([기록](#2026-12-29-macos-27과-도구를-올린-변경-창)).
2. (됨, 2026-12-29) 소유자가 Jenkins가 쓰는 Node를 `.node-version`과 같게 맞췄습니다(launchd 설정의 Node 경로, `mac-mini-restore.md`의 "Node를 올릴 때"). 이 변경을 병합하기 전에 마쳐야 하는 일입니다. 맞지 않으면 병합한 날 밤의 Verify 단계가 첫 줄에서 멈춥니다.
3. (됨, 2026-12-29) 이 변경을 병합했습니다. 병합한 날 밤부터 적용됩니다. 첫 밤(2026-12-30)은 Verify 단계의 작업 지침 검사에서 멈춰 발행이 쉬었고, 원인을 고쳤습니다([기록](#2026-12-30-야간-작업의-첫-밤)). `Jenkinsfile`을 바꾼 뒤에는 밤을 기다리지 말고 Jenkins에서 작업을 한 번 돌려 봅니다. `RUN_DEPLOY`를 끄면 발행 없이 검증부터 빌드까지 확인할 수 있습니다. 다만 그 실행도 전처리 단계에서 발행일이 없는 글에 날짜를 씁니다.
4. (됨, 2026-12-30) 고친 것을 병합한 뒤 소유자가 Jenkins에서 작업을 한 번 돌렸고, Verify 단계가 끝까지 통과해 발행됐습니다([기록](#2026-12-30-jenkins에서-끝까지-통과)).
5. (됨, 2026-12-30) 소유자가 연 변경 창에서 `.github/workflows/verify.yml`의 `verify-macos`를 빼고 지침 문서의 판정 설명을 고쳤습니다.

### 아직 확인하지 못한 것

- 예약된 시각에 혼자 도는 실행이 통과하는 것. 0시대의 예약 실행이 `just verify`를 끝까지 돌려 본 첫 밤(2026-12-31)에는 브라우저 검사에 닿기 전에 단위 테스트의 시간 초과로 멈췄습니다([기록](#2026-12-31-예약-실행은-시간-초과로-멈춤)). 그 시각에 Node와 브라우저를 쓰는 일이 낮보다 10배에서 20배 느렸습니다. 그래서 발행 시각을 5시대로 옮겼습니다. 5시대의 예약 실행은 아직 한 번도 돌지 않았습니다. Jenkins에서 끝까지 통과한 것은 소유자가 직접 돌린 실행 둘뿐입니다(2026-12-30 낮, 2026-12-31 새벽). 화면이 잠긴 상태에서 브라우저가 열리는지도 아직 못 봤습니다.
- 느려지는 까닭의 나머지. 그 Mac은 발행만 하는 기계가 아니고, 느렸던 세 밤(12-28, 12-29, 12-31) 모두 그 시각에 다른 일에 쓰이고 있었습니다(전원 기록). 잠자기는 아니었습니다. 사십여 분 뒤에 본 메모리는 스왑을 쓰는 상태였습니다. 화면 앞의 앱에 자원을 먼저 주는 macOS의 동작이 유력하지만, 그 동작을 켜고 끄며 재 보지는 않았습니다. 5시대에도 느린 밤이 생기면 이 까닭이 틀린 것이니 다시 봅니다.
- 흔들림으로 발행이 멈춘 밤의 수: 1 (2026-12-31, 시간 초과). 다이어그램을 그리는 Chrome이 한밤에 늦게 뜬 적도 있습니다(`Jenkinsfile`의 Preprocess 단계 주석). 다시 실행해서 통과시키는 설정도, 시간 제한을 늘리는 변경도 넣지 않았습니다. 둘 다 검사를 느슨하게 하는 변경이라 까닭을 없애는 쪽을 먼저 봅니다.
- 2단계에서 발행 빌드를 GitHub Actions로 옮기면 이 자리도 함께 옮겨야 합니다. 그때는 E2E 묶음이 Linux에서 시작되어야 합니다.

## Node 버전

`.node-version`이 유일한 기록입니다. 지금 값은 `24.24.0`입니다(2026-12-29의 변경 창에서 `24.14.0`에서 올렸습니다. 그 사이에 보안 릴리스가 여섯 번 있었습니다).

수동 접근성 검토 기록의 지문에는 Node, Astro, Vite, Playwright, axe의 정확한 버전이 들어갑니다. 2026-12-22에 같은 커밋을 Node 24.14.0과 24.24.0으로 돌렸을 때, 뒤쪽만 마지막 기록 대조에서 실패했습니다(`MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE`). 패치 버전만 달라도 실패합니다.

그래서 `just verify-fast`와 `just verify`는 시작하자마자 Node 버전을 봅니다. 다르면 이유를 적고 멈춥니다.

- `just verify`는 예외가 없습니다.
- `just verify-fast`는 CI 밖에서만 `VERIFY_NODE_MISMATCH=warn`으로 경고로 바꿀 수 있습니다. 이렇게 돌린 결과는 판정이 아닙니다. 다른 Node밖에 없는 환경에서 미리 살펴볼 때만 씁니다.

### Node를 올리는 절차

Node 보안 패치를 포함해, 올리는 일은 변경 창에서만 합니다.

1. `.node-version`을 고칩니다.
2. `/resume`과 `/portfolio`의 16개 상태를 다시 검토해 새 검토 기록을 같은 PR에 넣습니다(`docs/ops/accessibility-review-template.md`).
3. 소유자가 Mac의 새로 받은 사본에서 새 Node로 `just verify`가 끝까지 통과하는지 봅니다([Mac에서 직접 돌리기](#mac에서-직접-돌리기)). PR의 판정(`verify-linux`)은 브라우저 검사와 검토 기록의 대조를 돌지 않으므로, 이 단계를 건너뛰면 병합한 날 밤의 발행이 멈출 수 있습니다.
4. 병합한 날 Mac의 Node를 같은 값으로 바꾸고, launchd 설정의 Node 경로도 함께 바꿉니다. 전역으로 깐 `mmdc`도 새 Node로 옮깁니다(`docs/ops/mac-mini-restore.md`의 "Node를 올릴 때"). 야간 작업이 `just verify`를 부르므로 그날의 야간 작업 전에 마칩니다. Mac의 Node와 `.node-version`이 다른 채로 밤을 넘기면 그 밤은 발행되지 않습니다.

의존성을 자동으로 올리는 PR은 켜지 않습니다. 같은 이유입니다.

## 도구 버전이 정해지는 곳

| 도구 | 정해지는 곳 | 비고 |
| --- | --- | --- |
| Node | `.node-version` | 정확한 버전 |
| 사이트 의존성 (Astro, Vite, Playwright, axe 등) | `site/package-lock.json` | `npm ci` |
| Rust 의존성 | `preprocessor/Cargo.lock` | `--locked` |
| mermaid-cli (`mmdc`) | `verify.yml`의 `MERMAID_CLI_VERSION` | Mac은 `npm install -g`로 넣은 버전. 둘을 같이 올립니다 |
| just, d2, typst | Homebrew의 최신판 | 러너와 Mac 모두 Homebrew. 실행 로그의 "tool versions"에 찍힙니다 |
| Rust 컴파일러 | 러너 이미지의 stable, Mac은 Homebrew | 로그에 찍힙니다 |
| 러너 이미지 | `verify.yml`의 `runs-on` | `ubuntu-24.04` |
| 액션 | `verify.yml`의 커밋 해시 | checkout v7.0.1, setup-node v7.2.0 |

러너의 설치 순서는 `ops/verify/install-runner-tools.sh`에 있습니다. 개발 기계의 설치 순서는 `docs/ops/mac-mini-restore.md`의 "도구"입니다.

## Mac에서 직접 돌리기

```sh
just verify-install          # 새 클론이거나 의존성이 바뀐 뒤
cd site && npx playwright install && cd ..   # 브라우저가 없을 때 한 번
just verify
```

GitHub의 macOS 러너에서 `just verify`는 9~15분 걸렸습니다([실측 기록](#실측-기록), 그 작업을 빼기 전). 발행하는 Mac에서는 새로 받은 사본에서 처음 돌릴 때 3분대, 이어서 다시 돌릴 때 1분대였습니다(2026-12-29, 분 단위로 잰 값). 빠르게 볼 때는 `just verify-fast`를 씁니다.

이 명령들은 `content/`, `site/public/`, `site/dist/`를 픽스처의 것으로 덮어쓰고 시험용 글 하나를 `content/`에 남깁니다([검증이 남기는 것과 발행](#검증이-남기는-것과-발행)). 발행에 쓰는 작업 폴더가 아닌, 새로 받은 사본에서 돌리는 편이 안전합니다. 같은 폴더에서 돌렸다면, 발행은 실제 전처리를 다시 거친 뒤에 합니다. 야간 작업과 `just deploy`는 늘 실제 전처리부터 합니다.

터미널에서 직접 돌릴 때 알아 둘 것이 둘 있습니다.

- 다이어그램을 그리는 `mmdc`는 브라우저를 `PUPPETEER_EXECUTABLE_PATH`에서 찾습니다. 이 값이 없거나 데스크톱 Chrome을 가리키면 시험 볼트 전처리가 `mmdc needs a browser`를 찍고 멈출 수 있습니다. `~/.cache/puppeteer/chrome-headless-shell/` 아래의 실행 파일을 가리키게 합니다. 야간 작업의 실제 전처리 단계가 고르는 것과 같습니다. Playwright는 이 변수를 읽지 않습니다.
- 브라우저 검사는 Playwright가 내려받은 세 엔진을 씁니다. 운영체제가 그 빌드보다 새로우면 엔진이 열리지 않을 수 있습니다. 2026-12-29에 macOS 27에서 그랬습니다([실측 기록](#2026-12-29-macos-27과-도구를-올린-변경-창)).

## 실패를 읽는 법

| 보이는 것 | 뜻 | 할 일 |
| --- | --- | --- |
| `check-node-version: ERROR: node … is running` | Node가 `.node-version`과 다름 | 적힌 버전으로 바꿈 |
| `check-harness: …` | 작업 지침이 한 도구에만 다르게 읽히게 됨: 한 줄 파일에 다른 내용, 도구 전용 설정이나 하위 지침 파일, 지침 속의 도구나 모델 이름, 끊긴 링크 | 줄마다 적힌 대로 고침. 규칙은 `AGENTS.md`나 `harness/`로 옮김. Jenkins의 작업 폴더에서만 나고 줄의 경로가 저장소에 없는 폴더라면, 작업 폴더에 git이 무시하지 않는 파일이 생긴 것. 그 폴더를 `.gitignore`에 넣음("작업 폴더에 남는 것과 검사") |
| `MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE` | 묶인 파일이나 도구 버전이 검토 기록과 다름. 기록 대조는 마지막 단계라서, 이 오류가 났다면 브라우저 테스트는 모두 통과한 것(테스트가 실패하면 `PLAYWRIGHT_VERIFICATION_FAILED`가 먼저 남) | 의도한 변경이면 변경 창에서 재검토. 아니면 묶인 파일을 건드린 변경을 되돌림 |
| `STARTUP_TEARDOWN_FAILED` (Linux) | E2E를 Linux에서 돌림 | E2E는 macOS에서만 돎. 판정은 Mac의 야간 작업 |
| `BROWSER_ENGINE_LAUNCH_FAILED` (`startup.browser.launch`) | Playwright의 브라우저가 없음 | `cd site && npx playwright install`. 야간 작업은 Install 단계가 받음 |
| `BROWSER_PREFLIGHT_TIMEOUT` (`startup.browser.preflight`) | 브라우저 검사를 시작하기 전에 세 엔진을 한 번씩 열어 보는 점검이 2분 안에 끝나지 않음. 어느 엔진인지는 적히지 않음(Playwright가 엔진 하나를 여는 데 주는 시간이 3분이라 점검의 제한이 먼저 걸림) | 세 엔진을 따로 열어 어느 것이 멈추는지 봄. 운영체제가 Playwright의 브라우저 빌드보다 새로우면 변경 창에서 Playwright를 올림 |
| `N diagram render(s) failed`, `mmdc needs a browser` | 다이어그램용 브라우저를 띄우지 못함 | `PUPPETEER_EXECUTABLE_PATH`를 headless-shell로 맞춤("Mac에서 직접 돌리기") |
| `link-sweep: … has no emitted target`, `N undeclared broken link(s)` | 빌드 결과에 끊긴 내부 링크 | 링크나 파일 이름을 고침. 일부러 둔 것이면 `site/scripts/crossunit/known-broken-links.json`에 선언 |
| 작업이 15분쯤 기다리다 시작하지 못하고 취소됨 ("not acquired by Runner") | GitHub가 러너를 배정하지 못함. macOS 작업에서 잦았고(그래서 그 작업을 뺌), Linux 작업에서는 본 적 없음 | 실패한 작업만 다시 실행. 코드의 문제가 아님 |

실패한 테스트를 건너뛰거나 끄는 것으로 통과시키지 않습니다.

## 실측 기록

판정을 믿어도 되는지 직접 돌려 본 기록입니다. 워크플로, 러너 이미지, 도구 버전을 바꾸면 다시 재고, 날짜를 붙여 아래에 더합니다.

### 2026-12-25: 처음 켠 날

대상은 PR 12의 커밋 `bdff91e`입니다. Actions 실행 하나([51751474787](https://github.com/revenantonthemission/obsidian-custom-publish/actions/runs/51751474787))를 "Re-run all jobs"로 되풀이했습니다. 그래서 커밋과 워크플로가 매번 같습니다. 캐시를 쓰지 않으므로 매번 새 가상 머신이 저장소를 새로 받아 처음부터 빌드합니다. 시도 번호는 그 실행의 "Attempt"입니다.

| 시도 | `verify-linux` | `verify-macos` | macOS 러너를 기다린 시간 |
| --- | --- | --- | --- |
| 1 | 통과, 8분 54초 | 시작하지 못하고 취소됨 | 15분 2초 |
| 2 (실패한 작업만 다시 실행) | 다시 돌리지 않음 | 통과, 13분 52초 | 5분 4초 |
| 3 | 통과, 8분 58초 | 통과, 15분 26초 | 5분 5초 |
| 4 | 통과, 6분 3초 | 통과, 14분 19초 | 4초 |
| 5 | 통과, 6분 57초 | 통과, 16분 38초 | 5초 |
| 6 | 통과, 6분 56초 | 시작하지 못하고 취소됨 | 15분 1초 |
| 7 (실패한 작업만 다시 실행) | 다시 돌리지 않음 | 통과, 10분 8초 | 3초 |

작업 시간은 러너가 작업을 시작한 때부터 끝난 때까지입니다. 러너를 기다린 시간은 들어 있지 않습니다.

읽은 것:

- **테스트 판정은 흔들리지 않았습니다.** 실제로 돈 작업은 모두 통과했습니다. `verify-linux` 다섯 번 가운데 다섯 번, `verify-macos` 다섯 번 가운데 다섯 번입니다. 다섯 번은 문턱이지 증명이 아닙니다. 앞으로 PR마다 도는 실행이 기록을 더합니다.
- **러너 배정은 흔들렸습니다.** macOS 작업을 일곱 번 걸었고 그 가운데 두 번(시도 1, 6)은 러너를 받지 못해 GitHub가 15분 뒤에 취소했습니다. 작업에 붙은 설명은 "The job was not acquired by Runner of type hosted even after multiple attempts"와 "Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times."입니다. 2026-12-22의 시험에서도 같은 일이 있었습니다. 실패한 작업만 다시 실행하면 두 번 모두 통과했습니다. 아래의 고의 결함 실행까지 합치면 이날 macOS 작업을 9번 걸어 3번이 이렇게 취소됐습니다.
- **그래서 "5회 연속 통과"는 이렇게 읽었습니다.** 같은 커밋에서 작업마다 다섯 번 통과했고 실패한 판정은 없습니다. 다만 손대지 않고 끝까지 간 실행은 다섯 번 가운데 세 번(시도 3, 4, 5)이고, 나머지 두 번은 다시 실행이 필요했습니다.
- **걸리는 시간.** Linux 작업은 6~9분, macOS 작업은 10~17분입니다. 그 가운데 `just verify` 자체는 9~15분입니다. 도구 설치는 1분이 안 걸립니다.
- **토큰.** 실행 로그의 "GITHUB_TOKEN Permissions"에 `Contents: read`와 `Metadata: read`만 찍혔습니다.
- **통과한 내용** (시도 2의 macOS 로그). Rust 테스트 전부, 단위 테스트 638개(파일 56개), 속성 테스트 36개, 40쪽 빌드, 링크 검사(`810 internal references across 40 pages resolve, apart from 1 declared known broken link(s)`), 교차 단위 검사 16개, `{"command":"test:e2e","result":"pass"}`.
- **도구 버전** (같은 로그). 러너 이미지 `macos-26-arm64` 20261215.0569.1, just 1.59.0, d2 0.11.0, typst 0.15.1, cargo와 rustc 1.100.1, Chrome 159.0.8154.59.

### 2026-12-28: 나흘 동안의 러너 배정

2026-12-25부터 12-28까지 `verify` 워크플로의 끝난 실행 25개를 GitHub API로 세었습니다. 시도마다 작업의 결론과 돈 단계의 수를 읽었습니다. 단계가 하나도 돌지 않고 취소된 작업이 러너를 받지 못한 작업입니다.

| 작업 | 건 횟수 | 끝까지 돎 | 러너를 받지 못해 취소됨 | 새 push에 밀려 취소됨 |
| --- | --- | --- | --- | --- |
| `verify-macos` | 37 | 21 (통과 19, 실패 2) | 14 | 2 |
| `verify-linux` | 38 | 37 (통과 35, 실패 2) | 0 | 1 |

읽은 것:

- **macOS 작업은 열 번에 네 번 러너를 받지 못했습니다.** 밀려난 2번을 빼면 35번 가운데 14번(40%)입니다. 나흘 모두에서 있었습니다. Linux 작업은 모두 2~3초 안에 러너를 받았습니다.
- **다시 걸면 대개 받았습니다.** 러너를 받지 못한 뒤 다시 건 일이 일곱 번이고, 여섯 번은 첫 다시 실행에서, 한 번은 두 번째에서 받았습니다. 한 번 취소될 때마다 15분을 기다립니다.
- **병합 직후 `develop`에서 도는 실행**은 끝난 9번 가운데 6번이 macOS 취소로 남았습니다. 다시 걸지 않으면 `develop`의 검사 표시가 실패로 남습니다.
- **브라우저 검사만 잡은 결함은 없었습니다.** macOS 작업의 실패 2번은 링크 검사(일부러 넣은 결함)와 macOS에서만 실패한 Rust 테스트였습니다. 둘 다 브라우저 검사에 닿기 전입니다. 다만 나흘은 짧고, 그 사이의 변경은 화면보다 전처리기와 렌더러에 몰려 있었습니다.

이 기록을 보고 소유자가 브라우저 검사의 판정 자리를 옮겼습니다([Mac의 야간 판정](#mac의-야간-판정)).

### 고의 결함에서 실패하는가

픽스처 글 `fixtures/vault/Notes/Simple Post.md`의 끝에 없는 글로 가는 링크 한 줄을 넣은 커밋(`2368c1b`)을 올렸습니다.

| 작업 | 결과 | 멈춘 곳 |
| --- | --- | --- |
| `verify-linux` | 실패, 7분 8초. 다시 실행에서도 실패, 8분 36초 | "Content check" 단계(`just verify-content`). 그 앞의 테스트와 빌드 단계는 통과 |
| `verify-macos` | 첫 시도는 러너를 받지 못해 취소됨. 다시 실행에서 실패, 9분 50초 | "Full verification" 단계 안의 링크 검사. 그 앞의 테스트와 빌드는 통과했고 브라우저 검사는 시작하지 않음 |

두 작업의 로그에 같은 줄이 찍혔습니다. Actions 실행은 [51769122759](https://github.com/revenantonthemission/obsidian-custom-publish/actions/runs/51769122759)입니다.

```text
link-sweep: /posts/post-with-transclusion/index.html -> /posts/this-post-does-not-exist has no emitted target
link-sweep: /posts/simple-post/index.html -> /posts/this-post-does-not-exist has no emitted target
link-sweep: 2 undeclared broken link(s) and 0 stale declaration(s) across 40 pages
error: recipe `verify-content` failed on line 104 with exit code 1
```

이 결함은 Rust 테스트, 단위 테스트, 속성 테스트, 사이트 빌드를 모두 지나가고 링크 검사에서만 걸립니다. 한 줄을 넣었는데 두 쪽이 걸린 것은 이 글을 다른 글이 통째로 끼워 넣기 때문입니다. 이 줄을 되돌린 커밋은 `c9da7cc`입니다. 되돌린 뒤의 실행 결과는 PR 12의 검사 기록에 남습니다.

Actions에서 일으켜 보지 않은 결함도 있습니다. 테스트를 깨뜨리는 코드 변경과, 묶인 파일을 건드리는 변경입니다. 앞의 것은 테스트 명령이 실패하면 레시피가 그 줄에서 멈춘다는 점에 기대고 있습니다. 뒤의 것과 같은 대조가 Node 버전 차이로 실패하는 것은 2026-12-22에 봤습니다.

### 다른 Node에서 멈추는가

Node 22.24.0이 깔린 Linux 컨테이너에서 가드를 불렀습니다.

| 호출 | 결과 |
| --- | --- |
| `just verify-node --strict` | `check-node-version: ERROR: node 22.24.0 is running, but .node-version pins 24.14.0. …`를 찍고 종료 코드 1 |
| `VERIFY_NODE_MISMATCH=warn`을 주고 `--overridable` | 같은 내용을 WARNING으로 찍고 계속함. 끝에 "this run is not a verdict" |
| 위와 같고 `CI=true` | 다시 ERROR, 종료 코드 1 |

Actions의 러너는 `.node-version`에 적힌 Node를 받으므로, 이 실패를 Actions에서 일으켜 보지는 않았습니다.

### 2026-12-29: macOS 27과 도구를 올린 변경 창

발행하는 Mac에서 `just verify`를 처음 돌렸습니다. 브라우저 검사가 시작 점검에서 멈췄습니다.

| 본 것 | 결과 |
| --- | --- |
| Mac의 운영체제 | macOS 27.3.1 |
| 시험 볼트 전처리, 단위와 속성 테스트, 빌드, 링크 검사, 교차 단위 검사 16건 | 통과 |
| 브라우저 검사의 시작 점검 | `BROWSER_PREFLIGHT_TIMEOUT`(120초). 테스트는 하나도 시작하지 못함 |
| 세 엔진을 따로 열어 봄 (두 번씩) | Chromium과 WebKit은 0.1~0.3초에 열림. Firefox는 두 번 다 100초 동안 열리지 않음 |
| 멈춘 Firefox가 남긴 기록 | 샌드박스 확장 거부(`sandbox_extension_issue_file_to_process failed`)와 그래픽 오류(`RenderCompositorSWGL failed mapping default framebuffer`) |

원인은 Playwright 1.61.1에 든 Firefox(빌드 1532)가 macOS 27에서 열리지 않는 것입니다. Playwright 저장소의 이슈 42082가 같은 두 줄을 증상으로 적었고, Chromium과 WebKit은 영향이 없다고 합니다. 여러 프로젝트가 Playwright 1.65부터 macOS 27에서 Firefox가 다시 열린다고 적었습니다. Actions의 `macos-26` 러너는 macOS 26이라 같은 코드가 통과했습니다. 러너 이미지를 macOS 27로 올리는 날에는 Playwright가 그 전에 올라가 있어야 합니다.

올리기 전에 새 버전이 그 Mac에서 열리는지 먼저 봤습니다. 저장소 밖의 임시 폴더에 Playwright 1.66.1만 깔아 세 엔진을 두 번씩 열고 닫았습니다.

| 엔진 (Playwright 1.66.1, macOS 27.3.1) | 첫 번째 | 두 번째 |
| --- | --- | --- |
| Chromium | 열고 닫음, 1.2초 | 0.1초 |
| Firefox | 열고 닫음, 1.9초 | 0.6초 |
| WebKit | 열고 닫음, 2.3초 | 0.2초 |

그래서 변경 창을 열어 도구를 올렸습니다. 재검토를 부르는 변경은 한 창에 모으는 규칙에 따라 보안 패치와 Node도 함께 올렸습니다.

| 올린 것 | 전 | 후 | 왜 |
| --- | --- | --- | --- |
| `@playwright/test` | 1.61.1 | 1.66.1 | macOS 27에서 Firefox가 열려야 함. Chromium 161, Firefox 162.0.1, WebKit 27.2가 들어 있음 |
| `vite` | 8.3.5 | 8.3.8 | 치명 등급 권고 GHSA-p4f5-76q4-ffq7(네트워크에 드러난 개발 서버에서 원격 코드 실행). 발행된 사이트는 정적 파일이라 해당이 없고, 개발 서버를 띄우는 기계의 문제 |
| `vitest`, `@vitest/coverage-v8` | 4.1.10 | 4.1.12 | 보통 등급 권고 둘(테스트 도구의 파일 읽기와 코드 주입) |
| `parse5`, `hast-util-raw`, `hast-util-from-html` | 7.3.0, 9.1.0, 2.0.3 | 8.1.1, 9.2.2, 2.1.0 | 높음 등급 권고(HTML 해석기의 서비스 거부) |
| `semver`, `fast-xml-parser` | | 패치 | 보통 등급 권고(정규식과 검사기가 긴 입력에서 느려짐) |
| Node | 24.14.0 | 24.24.0 | 그 사이의 보안 릴리스 여섯 번. 블로그 서버가 이 Node로 돎 |

`npm audit`의 권고는 22건(치명 1, 높음 5, 보통 12, 낮음 4)에서 13건(높음 2, 보통 7, 낮음 4)이 됐습니다. 남은 것은 깨지지 않게 올릴 수 있는 버전이 없는 것들입니다.

| 남은 것 | 등급 | 어디서 오나 | 왜 두었나 |
| --- | --- | --- | --- |
| `domutils`, `css-what`, `css-select` | 높음, 보통 | `astro` 안의 `svgo` 4.1.0, `@astrojs/preact` 안쪽의 `node-html-parser` 6 | 둘 다 빌드 도구 안쪽의 패키지이고, 지은 사이트의 스크립트에는 들어가지 않음. 권고는 깊게 겹친 문서나 선택자로 일을 멈추게 하는 것과 선택자를 다시 적을 때의 CSS 주입. `svgo`와 `vite-prerender-plugin`은 최신 버전도 고쳐지기 전 버전을 요구함. npm이 내놓는 길은 `@astrojs/preact`를 4.0.3으로 내리는 것뿐 |
| `katex` | 낮음 | 직접 의존성 | 0.18.2부터 고쳐졌지만 `rehype-katex`는 최신(7.0.1)도 0.16 대를 요구함. 권고는 이미 일어난 프로토타입 오염이 신뢰 제한을 비켜 가는 것 |
| `astro` | 낮음, 보통 | 직접 의존성 | 낮음(동적 태그 이름의 속성 주입)은 7.4.5부터, 보통(`@astrojs/node`의 이미지 엔드포인트)은 7.4.7부터 고쳐짐. 이 사이트는 어댑터 없는 정적 출력(`output: 'static'`)이라 보통 쪽은 해당이 없고, 동적 태그 이름을 쓰는 곳은 찾지 못함. 올리면 바뀌는 범위가 커서(7.4.13은 안쪽 의존성이 크게 바뀌고, 7.5.4는 Vite 8.4와 새 번들러가 따라와 잠금 파일이 6천 줄 넘게 바뀜) 이 창에 넣지 않음 |

`npm audit fix`를 그대로 돌리면 Astro가 7.5.4까지 올라갑니다. 그래서 올릴 패키지를 이름으로 짚었습니다(`npm update --package-lock-only <이름들>`).

지은 결과를 올리기 전과 대조했습니다(시험 볼트, 같은 Node).

| 대조한 것 | 결과 |
| --- | --- |
| 파일 수 | 239개로 같음 |
| 40쪽 가운데 39쪽 | 스크립트 묶음 네 개의 파일 이름(해시)만 다름 |
| 나머지 1쪽 (`post-with-code`) | 그것에 더해 표 안팎의 공백 위치만 다름. 공백을 빼면 같고 길이도 같음. 새 HTML 해석기가 표 안의 줄바꿈을 표 밖으로 옮기지 않음 |
| 스크립트 묶음 | 셋은 크기가 같고, `client` 하나가 96바이트 늘어남 |
| `just verify-fast` (Linux, Node 24.14.0, Playwright와 보안 패치까지) | 통과. 단위 1241건, 속성 36건, 40쪽 |

도구를 올린 뒤에 본 것입니다. 시간은 분 단위로 잰 값입니다.

| 어디서 | 무엇을 | 결과 |
| --- | --- | --- |
| 발행하는 Mac (macOS 27.3.1, Node 24.24.0), 새로 받은 사본, 새 검토 기록을 넣기 전 | `just verify` | 3분대에 `MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE` 하나로 끝남. 기록 대조는 마지막 단계라서 브라우저 테스트는 모두 통과한 것 |
| 같은 Mac, 소유자가 16개 상태를 다시 검토해 새 기록을 넣은 뒤 | `just verify` | 종료 코드 0, 1분대, `"result":"pass"`. 이 Mac에서 전체 검증이 끝까지 통과한 첫 기록 |
| Actions (`macos-26`, Node 24.24.0), 새 기록을 넣기 전 | `verify-macos` | 같은 오류 하나로 끝남. 오류에 적힌 검토 대상의 지문이 Mac에서 나온 값과 같음 |
| Actions, 새 기록을 넣은 뒤 | `verify-linux`, `verify-macos` | 둘 다 통과. 단위 1241건, 속성 36건, 교차 단위 16건, E2E 통과. `verify-macos`는 러너를 받지 못해 두 번 취소된 뒤 세 번째 시도에서 돎 |

Jenkins의 Verify 단계로 돌린 것은 아닙니다. 터미널에서 돌렸고, 다이어그램용 브라우저는 "Mac에서 직접 돌리기"에 적은 대로 지정했습니다.

이 변경 뒤에 달라지는 것이 하나 있습니다. 이력서 PDF를 새로 내는 명령(`resume:pdf --prepare`)은 설치된 Playwright의 버전을 적고, 영수증 검증은 그 값이 `site/src/lib/profile/resume-evidence.ts`의 `RESUME_TOOL_VERSIONS`(지금 `1.61.1`)와 같기를 요구합니다. 그래서 새 이력서 PDF는 그 상수를 올리는 변경과 함께 내야 합니다. 이미 낸 PDF와 그 기록은 그대로이고 사이트 빌드와 검증에는 영향이 없습니다.

### 2026-12-30: 야간 작업의 첫 밤

야간 작업이 `just verify`를 부르게 한 변경을 병합한 뒤의 첫 실행입니다. 발행이 쉬었습니다.

| 본 것 | 결과 |
| --- | --- |
| 운영 사이트의 `/build.json` (사이트 밖에서, 01:00과 01:30 KST) | 전날 값 그대로. 첫 화면은 200. 사이트는 전날 발행 그대로 |
| Jenkins의 그 빌드 기록 (소유자가 읽어 준 단계와 오류 줄) | Checkout, Install을 지나 Verify에서 실패. 00:26 KST에 시작해 같은 분에 끝남 |
| Node 대조 | 통과(`node 24.24.0 matches .node-version`). 전날 바꾼 Node 경로가 Jenkins에 적용된 것 |
| 멈춘 곳 | `verify-harness` 레시피가 종료 코드 1. Preprocess, Build Site, Deploy는 돌지 않음. 볼트에 날짜가 쓰이지 않음 |
| 그 기록의 `check-harness:` 줄 | 한 건: `.cargo/registry/src/…/zerocopy-0.8.42/AGENTS.md`. 다른 것은 없음 |

원인은 작업 폴더 안의 cargo 홈입니다. 야간 작업은 `CARGO_HOME`을 작업 폴더의 `.cargo/`로 잡고, 작업 지침 검사는 git이 추적하거나 추가할 파일을 모두 봅니다. `.cargo/`가 `.gitignore`에 없어서, 의존성 `zerocopy`가 제 소스에 넣어 둔 `AGENTS.md`가 이 저장소의 지침 파일로 읽혔습니다.

| 되살려 본 것 (작업 세션, Linux) | 결과 |
| --- | --- |
| 작업 사본 안의 `.cargo/registry/src/`에 의존성 소스를 두고 `just verify-harness` | 종료 코드 1, 한 건. Jenkins의 기록과 같은 파일 |
| `.gitignore`에 `/.cargo/`를 넣은 뒤 같은 명령 | 통과 |
| 새 테스트(작업 폴더에 두는 폴더를 git이 무시하는가) | 통과. `.gitignore`의 그 줄을 빼면 실패 |
| cargo 홈을 작업 사본 안에 둔 채 `just verify-fast` (Node 대조는 경고 모드) | 통과. Rust 683건, 단위 1251건, 속성 36건, 40쪽 |

읽은 것:

- **전에 드러나지 않은 까닭.** 터미널과 Actions에서는 cargo 홈이 홈 폴더에 있습니다. 작업 폴더 안에 두는 곳은 Jenkins뿐입니다. 전의 야간 작업은 작업 지침 검사를 부르지 않았습니다. 이 변경을 올릴 때 Jenkins에서 돌려 보지 못했습니다.
- **검사가 약해졌는가.** 작업 지침 검사가 보지 않는 폴더가 하나 늘었습니다(`/.cargo/`). 저장소에 들어올 수 없는 빌드 캐시이고, 검사의 뜻(무시되는 것은 보지 않는다)은 그대로입니다.
- **고친 뒤에도 못 본 것.** Verify 단계의 나머지와 그 뒤의 단계는 Jenkins에서 아직 돌지 않았습니다. 다음 실행이 다시 첫 시험입니다. (같은 날 낮에 통과했습니다. 아래 기록.)

### 2026-12-30: Jenkins에서 끝까지 통과

`.cargo/`를 git이 무시하게 한 변경을 병합한 뒤, 소유자가 Jenkins에서 작업을 한 번 직접 돌렸습니다. `just verify` 전체(브라우저 검사 포함)가 Jenkins의 Verify 단계로 끝까지 통과한 첫 기록입니다.

| 본 것 (사이트 밖에서, 읽기만) | 결과 |
| --- | --- |
| 고친 변경의 병합 | 10:38 KST |
| 운영 사이트의 `/build.json` | 커밋이 그 병합 커밋, 지은 시각 10:44 KST |
| 첫 화면 | 200 |
| 감시자(`check-published-build.mjs --report-only`) | `fresh` |
| 소유자의 말 | 발행됨 (11:01 KST) |

읽은 것:

- **Verify 단계가 통과했습니다.** 발행은 Verify 단계 뒤에만 돕니다(`site/tests/unit/nightly-verify-order.test.ts`가 지키는 순서). 그 병합 커밋으로 발행됐으므로, 그 커밋의 `just verify`가 Jenkins에서 통과한 것입니다. Jenkins의 기록을 직접 읽은 것은 아닙니다.
- **걸린 시간.** 병합에서 사이트를 지은 시각까지 6분이 안 됩니다. 그 안에 받기, 설치, 검증, 실제 전처리가 들어 있습니다. Verify 단계만의 시간은 Jenkins의 화면에 있고 여기에는 적지 못했습니다. 45분 제한에는 넉넉합니다.
- **조건.** 소유자가 낮에 직접 돌린 실행입니다. 예약된 0시대의 실행은 그날 밤이 처음입니다(그 밤의 기록은 아래 2026-12-31).
- **같은 날 연 변경 창에서 `verify-macos`를 뺐습니다.** 그 뒤의 판정 자리는 [GitHub Actions 판정](#github-actions-판정)과 [Mac의 야간 판정](#mac의-야간-판정)에 있습니다.

### 2026-12-31: 예약 실행은 시간 초과로 멈춤

0시대의 예약 실행이 `just verify`를 끝까지 돌려 본 첫 밤입니다. 발행이 쉬었습니다. 코드는 전날 낮에 같은 Jenkins에서 통과한 그 커밋입니다. 소유자가 Jenkins의 빌드 기록을 읽기 전용으로 열어 주어, 이번에는 기록을 직접 읽었습니다.

| 본 것 | 결과 |
| --- | --- |
| 시작 | 00:26 KST, 예약 실행 |
| 멈춘 곳 | Verify 단계, `just verify-fast`의 단위 테스트(`npm run test:unit`) |
| 단위 테스트 | 파일 67개 가운데 15개 실패. 1251건 가운데 10건 실패, 1217건 통과, 24건은 돌지 못함 |
| 실패의 종류 | 모두 시간 초과. `Test timed out in 30000ms` 10건, `Hook timed out in 75000ms` 3건과 거기에 딸린 공유 빌드 실패. 값이 틀린 단언은 0건 |
| 닿지 못한 것 | 속성 테스트, 사이트 빌드, 링크 검사, 교차 단위, E2E |
| 뒤 단계 | Preprocess, Build Site, Deploy는 돌지 않음. 볼트에 날짜가 쓰이지 않음 |
| 사이트 | 전날 10:44 KST의 발행 그대로. 첫 화면 200 |
| 그 뒤 | 소유자가 01:07 KST에 직접 돌린 실행은 통과. 01:11 KST에 발행됨(`/build.json`으로 확인) |
| 소유자의 결정 | 발행 시각을 5시대로 옮김(같은 날, 변경 창). `Jenkinsfile`의 `triggers` 한 줄 |

Jenkins의 빌드 기록에서 읽은 걸린 시간입니다. 12-29 밤까지는 옛 검증 단계이고 테스트 수가 다르지만, 단위 테스트와 속성 테스트는 같은 명령입니다.

| 실행 (KST) | 단위 테스트 수 | 단위 테스트 | 속성 테스트 | Verify 단계 | 결과 |
| --- | --- | --- | --- | --- | --- |
| 12-26 00:26, 예약 | 638 | 12초 | 35초 | | 발행 |
| 12-27 00:26, 예약 | 954 | 20초 | 34초 | | 발행 |
| 12-28 00:26, 예약 | 990 | 98초 | 123초 | | 발행 |
| 12-29 00:26, 예약 | 1241 | 86초 | 119초 | | 발행 |
| 12-30 00:26, 예약 | | | | 작업 지침 검사에서 멈춤 | 쉼 |
| 12-30 10:39, 직접 | 1251 | 13초 | 33초 | 2분 37초 | 발행 |
| 12-31 00:26, 예약 | 1251 | 241초, 실패 | 닿지 못함 | 5분 5초에 실패 | 쉼 |
| 12-31 01:07, 직접 | 1251 | 21초 | 34초 | 2분 48초 | 발행 |

같은 커밋의 12-30 낮과 12-31 밤을 견주면 이렇습니다.

| 견준 것 | 낮 | 밤 |
| --- | --- | --- |
| `npm ci` | 7초 | 36초 |
| 단위 테스트 파일 67개 | | 파일마다 걸린 시간의 가운데값이 낮의 17배 |
| Rust 테스트 가운데 Rust만 도는 묶음 (427건) | 0.13초 | 0.12초 |
| Rust 테스트 가운데 시험 볼트를 끝까지 변환하는 묶음 다섯 (다이어그램 도구를 부름) | 1초에서 2초 | 5초에서 16초 |

읽은 것:

- **코드의 결함이 아닙니다.** 같은 커밋이 열네 시간 전에도, 사십 분 뒤에도 같은 Jenkins에서 통과했습니다. 실패는 모두 시간 초과입니다.
- **느려진 것은 Node와 브라우저를 쓰는 일입니다.** Rust만 도는 테스트는 낮과 같은 속도였습니다. 기계 전체가 느려진 것이 아닙니다.
- **이 밤만의 일이 아닙니다.** 12-28과 12-29 밤에도 단위 테스트가 낮의 일곱 배쯤 걸렸습니다. 시간 제한(테스트 30초, 준비 75초)을 넘지 않아 지나갔습니다.
- **잠자기는 아닙니다.** 소유자가 읽은 전원 기록에 그 시각의 잠들기와 깨기가 없습니다. Jenkins 서비스의 실행 등급도 기본값입니다(배경 등급이 아닙니다).
- **그 시각에 Mac이 다른 일에 쓰이고 있었습니다.** 전원 기록으로 보면 느렸던 세 밤(12-28, 12-29, 12-31)이 모두 그랬습니다. 사십여 분 뒤에 본 메모리는 스왑을 쓰는 상태였습니다. 그때 직접 돌린 실행은 낮과 비슷한 속도였습니다. 까닭으로 가장 유력한 것은 화면 앞의 앱에 자원을 먼저 주는 macOS의 동작이지만, 확인하지는 못했습니다.
- **고친 것.** 발행 시각을 그 Mac을 쓰지 않는 5시대로 옮겼습니다. `Jenkinsfile`의 `triggers`는 그 파일로 한 번 돌아야 Jenkins에 등록됩니다(Jenkins의 알려진 동작, JENKINS-47539). 그래서 병합한 뒤 소유자가 Jenkins에서 한 번 직접 돌립니다. 돌리지 않으면 다음 0시대에 옛 시각으로 한 번 더 돌고, 그 실행이 새 시각을 등록합니다.
- **하지 않은 것.** 시간 제한을 늘리지 않았고 테스트를 끄지 않았습니다. 실패하면 다시 돌리는 설정도 넣지 않았습니다.
- **`verify-macos`를 뺀 변경과는 따로입니다.** 이 밤에 돈 것은 그 변경이 들어가기 전의 `develop`이고, 그 변경은 야간 작업을 바꾸지 않습니다.

### 아직 재지 않은 것

- 예약된 시각에 통과한 실행의 Verify 시간. 직접 돌린 실행은 2분 37초와 2분 48초였습니다(위 2026-12-31의 기록).
- 포크에서 온 PR. 토큰이 읽기 전용이고 비밀이 없으므로 같은 결과여야 하지만, 실제 포크 PR로 본 적은 없습니다.

## 아직 판정에 들어가지 않은 것

- **HIG 검사 묶음.** GitHub의 macOS 러너에서 네 번 돌려 네 번 모두 실패했습니다(2026-12-22). 러너의 성능 수치와 WebKit 시간 초과가 원인이라 러너에서는 판정하지 않습니다. Mac의 야간 검증에 넣을지는 소유자가 정합니다. 그 전까지는 묶인 화면을 바꾼 PR에서 사람이 Mac에서 `just verify-hig`를 돌립니다.
- **HIG 검사 묶음은 야간 작업에도 없습니다.** 야간 작업의 Verify 단계는 `just verify`를 부르고([Mac의 야간 판정](#mac의-야간-판정)), `just verify-hig`는 부르지 않습니다.
- **필수 검사와 브랜치 규칙.** 규칙의 정의와 켜는 순서는 [branch-rules.md](branch-rules.md)에 있습니다. 아직 켜지 않았습니다. 지금은 검사가 실패해도 병합이 막히지 않습니다. 필수 검사로 걸 것은 `verify-linux` 하나입니다. `verify-macos`는 2026-12-30의 변경 창에서 워크플로에서 뺐습니다. 러너를 받지 못해 취소되는 일이 잦아(나흘 동안 35번 가운데 14번) 소유자가 브라우저 검사의 판정을 Mac의 야간 작업으로 옮기기로 정했기 때문입니다(2026-12-28). 규칙은 소유자가 켭니다.
- **검토 기록의 대조를 PR에서 돌리는 길.** 지금은 E2E의 마지막 단계라 브라우저와 macOS가 있어야 돕니다. 브라우저 없이 Linux에서 돌 수 있게 떼어 내면 묶인 파일을 검토 없이 바꾼 변경을 PR에서 다시 잡을 수 있습니다. 아직 하지 않았습니다.
