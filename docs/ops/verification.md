# 검증과 병합 판정

`develop`과 `main`에 들어가는 변경이 "검증됐다"는 말의 뜻을 한 곳에 적습니다. 사람, AI 도구, CI가 모두 같은 명령을 씁니다. 특정 도구나 모델에 기대지 않습니다.

## 한 줄 요약

- 검증의 정의는 `Justfile`의 `verify` 계열 레시피입니다.
- 병합 판정은 GitHub Actions의 `verify` 워크플로가 내립니다. 워크플로는 러너를 준비하고 레시피를 부를 뿐, 검사 내용을 따로 갖지 않습니다.
- 브라우저 검사는 발행하는 Mac의 야간 작업도 발행 전에 돌립니다. 같은 레시피(`just verify`)를 부릅니다. 소유자가 브라우저 검사의 판정 자리를 GitHub의 macOS 러너에서 이쪽으로 옮기기로 정했고(2026-12-28), 지금은 옮기는 중이라 둘 다 돕니다. [Mac의 야간 판정](#mac의-야간-판정)에 있습니다.
- Node는 `.node-version`에 적힌 버전과 정확히 같아야 합니다.

## 레시피

| 명령 | 판정하는 것 | 도는 곳 |
| --- | --- | --- |
| `just verify-node` | 실행 중인 Node가 `.node-version`과 같은지 | 어디서나 |
| `just verify-install` | (검사 아님) 사이트 의존성을 잠금 파일대로 새로 설치 | 새 클론, CI |
| `just verify-harness` | 작업 지침이 어떤 AI 도구에서도 같게 읽히는지: `AGENTS.md` 한 벌, 도구 전용 파일은 불러오는 한 줄뿐, 도구 전용 설정과 하위 지침 파일 없음, 지침에 도구나 모델 이름 없음 ([harness/README.md](../../harness/README.md)) | 어디서나 |
| `just verify-fast` | 위의 지침 검사, 운영 스크립트(`ops/verify/`, `ops/watch/`)의 테스트, Rust 테스트, 픽스처 볼트 전처리, 단위 테스트, 속성 테스트, 사이트 빌드. 브라우저 없음 | Linux, macOS |
| `just verify-content` | 빌드 결과의 내부 링크가 모두 실제 파일로 이어지는지 | Linux, macOS |
| `just verify` | 위 전부에 더해 교차 단위 no-JS 검사와 E2E 묶음 | macOS (Actions의 `verify-macos`, Mac의 야간 작업) |
| `just verify-hig` | HIG 브라우저 검사 묶음 (약 1,350개, 20분쯤) | Mac (판정에는 아직 안 들어감) |

`just verify`가 병합 판정의 전체입니다. `just verify-fast`는 그 가운데 브라우저가 필요 없는 부분입니다.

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
| `verify-macos` | `macos-26` | `just verify --trace off` |

- `develop`이나 `main`을 대상으로 한 PR, 두 브랜치로의 push, 수동 실행에서 돕니다.
- 경로 필터가 없습니다. 문서만 바꾼 PR에서도 돕니다. 건너뛴 검사는 필수 검사로 걸 수 없기 때문입니다.

### 두 운영체제를 쓰는 이유

- E2E 묶음은 macOS에서만 시작됩니다. Linux에서는 테스트 본문에 들어가기 전에, 저장소의 프로세스 감시가 브라우저 프로세스 그룹을 놓쳐 `STARTUP_TEARDOWN_FAILED`로 끝납니다(2026-12-22 실측).
- 링크 검사는 Linux에서 뜻이 더 큽니다. macOS의 파일 시스템은 한글 이름의 NFC와 NFD를 같은 파일로 찾아 주기 때문에, 이름이 어긋난 링크가 macOS에서는 드러나지 않습니다. Linux는 이름을 바이트로 비교합니다.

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

발행하는 Mac의 Jenkins는 매일 0시대에 `develop`을 발행합니다. 그 작업(`Jenkinsfile`)의 Verify 단계가 `just verify --trace off`를 부릅니다. Actions의 `verify-macos`가 부르는 것과 같은 레시피입니다. 검사 내용을 `Jenkinsfile`에 따로 적지 않습니다.

### 왜 여기서 돌리나

소유자가 2026-12-28에 정했습니다. 브라우저 검사(교차 단위 검사와 E2E 묶음)는 GitHub의 macOS 러너 대신 Mac의 야간 작업이 발행 전에 돌립니다.

- GitHub의 macOS 러너는 배정을 믿을 수 없었습니다. 나흘 동안 macOS 작업 35번 가운데 14번이 러너를 받지 못해 15분 뒤에 취소됐습니다([실측 기록](#2026-12-28-나흘-동안의-러너-배정)). 같은 기간 Linux 작업은 모두 2~3초 안에 러너를 받았습니다.
- E2E 묶음은 Linux에서 시작되지 않습니다([두 운영체제를 쓰는 이유](#두-운영체제를-쓰는-이유)). 그래서 Linux 작업으로 옮길 수 없습니다.
- Mac에 GitHub의 자체 호스팅 러너를 붙이지 않습니다. 공개 저장소에서는 포크의 PR이 그 기계에서 코드를 돌릴 수 있어 GitHub 문서도 쓰지 말라고 권합니다. 이 Mac에는 볼트와 터널 인증 파일이 있습니다.
- PR마다 Mac에서 돌리지 않습니다. 같은 이유입니다. 소유자가 검토해 병합한 코드만 이 Mac에서 돕니다.

### 달라지는 것

| 무엇 | 전 | 후 |
| --- | --- | --- |
| 브라우저 검사의 결과가 나오는 때 | PR에서, 병합 전 | 병합한 날 밤, 발행 전 |
| 브라우저 검사가 실패하면 | PR의 검사가 실패로 보임 | 그날 밤의 발행이 멈춤. 사이트는 앞의 발행 그대로 |
| PR에서 판정하는 것 | `verify-linux`와 `verify-macos` | `verify-linux`(브라우저가 필요 없는 전부와 링크 검사) |
| 야간 작업의 Verify 단계 | Rust, 단위, 속성 테스트 | `just verify` 전체 |

브라우저 검사를 깨뜨리는 변경이 병합되면 `develop`은 그날 밤 발행되지 않습니다. 화면, 스타일, 사이트 스크립트를 크게 바꾼 PR은 병합 전에 소유자가 Mac에서 `just verify`를 한 번 돌려 볼 수 있습니다([Mac에서 직접 돌리기](#mac에서-직접-돌리기)).

### 실패하면

Verify 단계가 실패하면 Preprocess, Build Site, Deploy 단계가 돌지 않습니다. 볼트를 읽기 전이라 날짜도 쓰이지 않습니다. 알게 되는 길과 볼 곳은 [monitoring.md](monitoring.md)의 "발행이 검증 때문에 멈췄을 때"에 있습니다.

Verify 단계에는 45분의 시간 제한이 있습니다. GitHub의 macOS 러너에서 같은 레시피는 9~17분에 끝났습니다. 브라우저가 멈춰도 그 밤의 작업과 뒤에 줄 선 작업이 끝없이 기다리지 않게 하려는 것입니다. 시간 제한으로 끝난 실행은 Jenkins에서 "중단됨"으로 보입니다.

### 검증이 남기는 것과 발행

검증과 발행이 한 작업 폴더에서 돕니다. 검증은 픽스처 볼트만 읽고 볼트에 아무것도 쓰지 않지만, [생성물을 덮어씁니다](#레시피가-덮어쓰는-것). 브라우저 검사는 여기에 더해 자기가 쓸 시험용 글 하나(`content/meta/fixture-e2e-post.json`, `content/posts/fixture-e2e-post.md`)를 `content/`에 써 넣고 지우지 않습니다. 2026-12-28에 Linux 컨테이너에서 E2E 묶음을 걸어 본 뒤(브라우저가 없어 브라우저를 띄우는 데서 멈췄고, 시험용 글은 그 전에 쓰였습니다) 바로 사이트를 빌드해 보니 그 글이 `/posts/fixture-e2e-post/`로 빌드에 들어갔습니다. 40쪽이 41쪽이 됐습니다.

이 글이 발행되지 않게 하는 것은 셋입니다.

| 장치 | 어디 | 지키는 테스트 |
| --- | --- | --- |
| 순서. 시험용 내용을 쓰는 단계는 모두 실제 전처리보다 앞에 있고, 실제 전처리는 사이트 빌드보다 앞에 있음 | `Jenkinsfile`의 단계 순서 | `site/tests/unit/nightly-verify-order.test.ts` |
| 실제 전처리가 쓰기 전에 `content/`의 관리 폴더(`posts`, `meta`, `assets`, `pages`)와 `manifest.json`을 모두 지움 | `preprocessor/src/output.rs` | 같은 테스트(시험용 글을 심어 둔 폴더에 실제 실행 파일을 돌림), `preprocessor/tests/publication_output.rs` |
| `manifest.json`에 없는 글이 `meta/`에 있으면 사이트 빌드가 `WR001`로 멈춤 | `site/src/lib/data.ts` | `site/tests/unit/content-data.test.ts` |

`site/public/`의 JSON 네 개와 `assets/`는 실제 전처리 뒤에 그날의 것으로 덮어쓰고(`assets/`는 남는 파일 없이 맞춤), `site/dist/`는 Build Site가 다시 만듭니다. 그래서 `Jenkinsfile`에서 Verify 단계를 Preprocess 뒤로 옮기거나, Preprocess 뒤에 픽스처를 쓰는 단계를 더하면 안 됩니다. 위 테스트가 실패합니다.

### Mac에 있어야 하는 것

- Jenkins의 PATH에 `just`와 `.node-version`과 같은 Node. `just verify`는 Node가 다르면 첫 줄에서 멈춥니다. 견본 plist(`ops/mac/launchd/homebrew.mxcl.jenkins.plist`)의 PATH가 그렇게 잡습니다.
- Playwright의 브라우저. Install 단계가 `npx playwright install`로 받습니다. 잠금 파일이 고정한 버전의 것을 처음 한 번 받고, 그 뒤에는 아무것도 하지 않습니다.
- 다이어그램을 그릴 Chrome. 전부터 같습니다.

교차 단위 검사는 포트 4326에, E2E는 그때그때 고른 포트에 서버를 띄웁니다. 블로그(8080)와 Jenkins(8081)와 겹치지 않습니다. 교차 단위 검사는 4326에 이미 떠 있는 서버가 있으면 그것을 씁니다. 중단된 실행이 서버를 남겼다면 다음 실행이 옛 빌드를 볼 수 있으니, 중단된 뒤에는 `lsof -nP -iTCP:4326 -sTCP:LISTEN`으로 남은 것이 없는지 봅니다.

### 옮기는 순서

1. 소유자가 Mac에서 `just verify`가 통과하는지 한 번 봅니다(새로 받은 사본에서).
2. 이 변경을 병합합니다. 병합한 날 밤부터 적용됩니다. 그 전에 Jenkins에서 `RUN_DEPLOY`를 끄고 한 번 돌려 보면 발행 없이 검증부터 빌드까지 확인할 수 있습니다. 다만 그 실행도 전처리 단계에서 발행일이 없는 글에 날짜를 씁니다.
3. 야간 작업이 한 번 통과하면, 변경 창에서 `.github/workflows/verify.yml`의 `verify-macos`를 빼고 지침 문서의 판정 설명을 고칩니다. 그때까지는 Actions의 macOS 작업도 그대로 돕니다.

### 아직 확인하지 못한 것

- Jenkins에서 이 단계가 실제로 도는지와 걸리는 시간. 이 저장소의 작업 세션에서는 Jenkins를 돌릴 수 없습니다.
- 한밤의 부하에서 브라우저 검사가 흔들리는지. 다이어그램을 그리는 Chrome이 한밤에 늦게 뜬 적이 있습니다(`Jenkinsfile`의 Preprocess 단계 주석). 흔들림으로 발행이 멈추는 밤이 생기면 그 수를 여기에 적고 다시 정합니다. 다시 실행해서 통과시키는 설정은 넣지 않았습니다.
- 2단계에서 발행 빌드를 GitHub Actions로 옮기면 이 자리도 함께 옮겨야 합니다. 그때는 E2E 묶음이 Linux에서 시작되어야 합니다.

## Node 버전

`.node-version`이 유일한 기록입니다. 지금 값은 `24.14.0`입니다.

수동 접근성 검토 기록의 지문에는 Node, Astro, Vite, Playwright, axe의 정확한 버전이 들어갑니다. 2026-12-22에 같은 커밋을 Node 24.14.0과 24.24.0으로 돌렸을 때, 뒤쪽만 마지막 기록 대조에서 실패했습니다(`MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE`). 패치 버전만 달라도 실패합니다.

그래서 `just verify-fast`와 `just verify`는 시작하자마자 Node 버전을 봅니다. 다르면 이유를 적고 멈춥니다.

- `just verify`는 예외가 없습니다.
- `just verify-fast`는 CI 밖에서만 `VERIFY_NODE_MISMATCH=warn`으로 경고로 바꿀 수 있습니다. 이렇게 돌린 결과는 판정이 아닙니다. 다른 Node밖에 없는 환경에서 미리 살펴볼 때만 씁니다.

### Node를 올리는 절차

Node 보안 패치를 포함해, 올리는 일은 변경 창에서만 합니다.

1. `.node-version`을 고칩니다.
2. `/resume`과 `/portfolio`의 16개 상태를 다시 검토해 새 검토 기록을 같은 PR에 넣습니다(`docs/ops/accessibility-review-template.md`).
3. Actions의 `verify-macos`가 통과하는지 봅니다.
4. 병합한 날 Mac의 Node를 같은 값으로 바꾸고, launchd 설정의 Node 경로도 함께 바꿉니다(`docs/ops/mac-mini-restore.md`).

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
| 러너 이미지 | `verify.yml`의 `runs-on` | `ubuntu-24.04`, `macos-26` |
| 액션 | `verify.yml`의 커밋 해시 | checkout v7.0.1, setup-node v7.2.0 |

러너의 설치 순서는 `ops/verify/install-runner-tools.sh`에 있습니다. 개발 기계의 설치 순서는 `docs/ops/mac-mini-restore.md`의 "도구"입니다.

## Mac에서 직접 돌리기

```sh
just verify-install          # 새 클론이거나 의존성이 바뀐 뒤
cd site && npx playwright install && cd ..   # 브라우저가 없을 때 한 번
just verify
```

GitHub의 macOS 러너에서 `just verify`는 9~15분 걸렸습니다([실측 기록](#실측-기록)). Mac에서는 아직 재지 않았습니다. 빠르게 볼 때는 `just verify-fast`를 씁니다.

이 명령들은 `content/`, `site/public/`, `site/dist/`를 픽스처의 것으로 덮어쓰고 시험용 글 하나를 `content/`에 남깁니다([검증이 남기는 것과 발행](#검증이-남기는-것과-발행)). 발행에 쓰는 작업 폴더가 아닌, 새로 받은 사본에서 돌리는 편이 안전합니다. 같은 폴더에서 돌렸다면, 발행은 실제 전처리를 다시 거친 뒤에 합니다. 야간 작업과 `just deploy`는 늘 실제 전처리부터 합니다.

## 실패를 읽는 법

| 보이는 것 | 뜻 | 할 일 |
| --- | --- | --- |
| `check-node-version: ERROR: node … is running` | Node가 `.node-version`과 다름 | 적힌 버전으로 바꿈 |
| `check-harness: …` | 작업 지침이 한 도구에만 다르게 읽히게 됨: 한 줄 파일에 다른 내용, 도구 전용 설정이나 하위 지침 파일, 지침 속의 도구나 모델 이름, 끊긴 링크 | 줄마다 적힌 대로 고침. 규칙은 `AGENTS.md`나 `harness/`로 옮김 |
| `MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE` | 묶인 파일이나 도구 버전이 검토 기록과 다름 | 의도한 변경이면 변경 창에서 재검토. 아니면 묶인 파일을 건드린 변경을 되돌림 |
| `STARTUP_TEARDOWN_FAILED` (Linux) | E2E를 Linux에서 돌림 | E2E는 macOS에서만 판정 |
| `BROWSER_ENGINE_LAUNCH_FAILED` (`startup.browser.launch`) | Playwright의 브라우저가 없음 | `cd site && npx playwright install`. 야간 작업은 Install 단계가 받음 |
| `link-sweep: … has no emitted target`, `N undeclared broken link(s)` | 빌드 결과에 끊긴 내부 링크 | 링크나 파일 이름을 고침. 일부러 둔 것이면 `site/scripts/crossunit/known-broken-links.json`에 선언 |
| 작업이 15분쯤 기다리다 시작하지 못하고 취소됨 ("not acquired by Runner") | GitHub가 macOS 러너를 배정하지 못함 | 실패한 작업만 다시 실행. 코드의 문제가 아님 |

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

### 아직 재지 않은 것

- Mac에서 `just verify`를 돌린 결과와 걸린 시간. Jenkins의 Verify 단계로 돌린 결과와 걸린 시간도 같습니다.
- 포크에서 온 PR. 토큰이 읽기 전용이고 비밀이 없으므로 같은 결과여야 하지만, 실제 포크 PR로 본 적은 없습니다.

## 아직 판정에 들어가지 않은 것

- **HIG 검사 묶음.** GitHub의 macOS 러너에서 네 번 돌려 네 번 모두 실패했습니다(2026-12-22). 러너의 성능 수치와 WebKit 시간 초과가 원인이라 러너에서는 판정하지 않습니다. Mac의 야간 검증에 넣을지는 소유자가 정합니다. 그 전까지는 묶인 화면을 바꾼 PR에서 사람이 Mac에서 `just verify-hig`를 돌립니다.
- **HIG 검사 묶음은 야간 작업에도 없습니다.** 야간 작업의 Verify 단계는 `just verify`를 부르고([Mac의 야간 판정](#mac의-야간-판정)), `just verify-hig`는 부르지 않습니다.
- **필수 검사와 브랜치 규칙.** 아직 켜지 않았습니다. 지금은 검사가 실패해도 병합이 막히지 않습니다. 필수 검사로 걸 것은 `verify-linux`입니다. `verify-macos`는 걸지 않습니다. 러너를 받지 못해 취소되는 일이 잦아(나흘 동안 35번 가운데 14번) 소유자가 브라우저 검사의 판정을 Mac의 야간 작업으로 옮기기로 정했고(2026-12-28), 야간 작업이 한 번 통과하면 이 작업을 워크플로에서 뺍니다. 규칙은 소유자가 켭니다.
