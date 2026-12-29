# 검증과 병합 판정

`develop`과 `main`에 들어가는 변경이 "검증됐다"는 말의 뜻을 한 곳에 적습니다. 사람, AI 도구, CI가 모두 같은 명령을 씁니다. 특정 도구나 모델에 기대지 않습니다.

## 한 줄 요약

- 검증의 정의는 `Justfile`의 `verify` 계열 레시피입니다.
- 병합 판정은 GitHub Actions의 `verify` 워크플로가 내립니다. 워크플로는 러너를 준비하고 레시피를 부를 뿐, 검사 내용을 따로 갖지 않습니다.
- Node는 `.node-version`에 적힌 버전과 정확히 같아야 합니다.

## 레시피

| 명령 | 판정하는 것 | 도는 곳 |
| --- | --- | --- |
| `just verify-node` | 실행 중인 Node가 `.node-version`과 같은지 | 어디서나 |
| `just verify-install` | (검사 아님) 사이트 의존성을 잠금 파일대로 새로 설치 | 새 클론, CI |
| `just verify-harness` | 작업 지침이 어떤 AI 도구에서도 같게 읽히는지: `AGENTS.md` 한 벌, 도구 전용 파일은 불러오는 한 줄뿐, 도구 전용 설정과 하위 지침 파일 없음, 지침에 도구나 모델 이름 없음 ([harness/README.md](../../harness/README.md)) | 어디서나 |
| `just verify-fast` | 위의 지침 검사, 운영 스크립트(`ops/verify/`, `ops/watch/`)의 테스트, Rust 테스트, 픽스처 볼트 전처리, 단위 테스트, 속성 테스트, 사이트 빌드. 브라우저 없음 | Linux, macOS |
| `just verify-content` | 빌드 결과의 내부 링크가 모두 실제 파일로 이어지는지 | Linux, macOS |
| `just verify` | 위 전부에 더해 교차 단위 no-JS 검사와 E2E 묶음 | macOS |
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
3. Actions의 `verify-macos`가 통과하는지 봅니다.
4. 병합한 날 Mac의 Node를 같은 값으로 바꾸고, launchd 설정의 Node 경로도 함께 바꿉니다. 전역으로 깐 `mmdc`도 새 Node로 옮깁니다(`docs/ops/mac-mini-restore.md`의 "Node를 올릴 때").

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

터미널에서 직접 돌릴 때 알아 둘 것이 둘 있습니다.

- 다이어그램을 그리는 `mmdc`는 브라우저를 `PUPPETEER_EXECUTABLE_PATH`에서 찾습니다. 이 값이 없거나 데스크톱 Chrome을 가리키면 시험 볼트 전처리가 `mmdc needs a browser`를 찍고 멈출 수 있습니다. `~/.cache/puppeteer/chrome-headless-shell/` 아래의 실행 파일을 가리키게 합니다. 야간 작업의 실제 전처리 단계가 고르는 것과 같습니다. Playwright는 이 변수를 읽지 않습니다.
- 브라우저 검사는 Playwright가 내려받은 세 엔진을 씁니다. 운영체제가 그 빌드보다 새로우면 엔진이 열리지 않을 수 있습니다. 2026-12-29에 macOS 27에서 그랬습니다([실측 기록](#2026-12-29-macos-27과-도구를-올린-변경-창)).

## 실패를 읽는 법

| 보이는 것 | 뜻 | 할 일 |
| --- | --- | --- |
| `check-node-version: ERROR: node … is running` | Node가 `.node-version`과 다름 | 적힌 버전으로 바꿈 |
| `check-harness: …` | 작업 지침이 한 도구에만 다르게 읽히게 됨: 한 줄 파일에 다른 내용, 도구 전용 설정이나 하위 지침 파일, 지침 속의 도구나 모델 이름, 끊긴 링크 | 줄마다 적힌 대로 고침. 규칙은 `AGENTS.md`나 `harness/`로 옮김 |
| `MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE` | 묶인 파일이나 도구 버전이 검토 기록과 다름. 기록 대조는 마지막 단계라서, 이 오류가 났다면 브라우저 테스트는 모두 통과한 것(테스트가 실패하면 `PLAYWRIGHT_VERIFICATION_FAILED`가 먼저 남) | 의도한 변경이면 변경 창에서 재검토. 아니면 묶인 파일을 건드린 변경을 되돌림 |
| `STARTUP_TEARDOWN_FAILED` (Linux) | E2E를 Linux에서 돌림 | E2E는 macOS에서만 판정 |
| `BROWSER_PREFLIGHT_TIMEOUT` (`startup.browser.preflight`) | 브라우저 검사를 시작하기 전에 세 엔진을 한 번씩 열어 보는 점검이 2분 안에 끝나지 않음. 어느 엔진인지는 적히지 않음(Playwright가 엔진 하나를 여는 데 주는 시간이 3분이라 점검의 제한이 먼저 걸림) | 세 엔진을 따로 열어 어느 것이 멈추는지 봄. 운영체제가 Playwright의 브라우저 빌드보다 새로우면 변경 창에서 Playwright를 올림 |
| `N diagram render(s) failed`, `mmdc needs a browser` | 다이어그램용 브라우저를 띄우지 못함 | `PUPPETEER_EXECUTABLE_PATH`를 headless-shell로 맞춤("Mac에서 직접 돌리기") |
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

이 변경 뒤에 달라지는 것이 하나 있습니다. 이력서 PDF를 새로 내는 명령(`resume:pdf --prepare`)은 설치된 Playwright의 버전을 적고, 영수증 검증은 그 값이 `site/src/lib/profile/resume-evidence.ts`의 `RESUME_TOOL_VERSIONS`(지금 `1.61.1`)와 같기를 요구합니다. 그래서 새 이력서 PDF는 그 상수를 올리는 변경과 함께 내야 합니다. 이미 낸 PDF와 그 기록은 그대로이고 사이트 빌드와 검증에는 영향이 없습니다.

### 아직 재지 않은 것

- Mac에서 `just verify`를 돌린 결과와 걸린 시간.
- 포크에서 온 PR. 토큰이 읽기 전용이고 비밀이 없으므로 같은 결과여야 하지만, 실제 포크 PR로 본 적은 없습니다.

## 아직 판정에 들어가지 않은 것

- **HIG 검사 묶음.** GitHub의 macOS 러너에서 네 번 돌려 네 번 모두 실패했습니다(2026-12-22). 러너의 성능 수치와 WebKit 시간 초과가 원인이라 러너에서는 판정하지 않습니다. Mac의 야간 검증에 넣을지는 소유자가 정합니다. 그 전까지는 묶인 화면을 바꾼 PR에서 사람이 Mac에서 `just verify-hig`를 돌립니다.
- **야간 발행 경로.** Jenkins의 Verify 단계는 Rust, 단위, 속성 테스트만 돕니다. 이 문서의 판정과 별개이고, `Jenkinsfile`은 이 레시피를 부르지 않습니다.
- **필수 검사와 브랜치 규칙.** 아직 켜지 않았습니다. 지금은 검사가 실패해도 병합이 막히지 않습니다. 반복 실행에서 테스트 판정은 흔들리지 않았지만, macOS 작업은 9번 가운데 3번 러너를 받지 못해 취소됐습니다([실측 기록](#실측-기록)). `verify-macos`를 필수 검사로 걸면 그런 때에는 다시 실행해 통과한 뒤에야 병합할 수 있습니다. 켜기 전에 셋 가운데 하나를 고릅니다. 손으로 다시 실행하는 절차를 그대로 둡니다. 또는 다른 macOS 러너 이미지에서 E2E가 도는지 시험합니다. 또는 취소된 작업을 자동으로 다시 실행하는 워크플로를 둡니다(쓰기 권한을 가진 워크플로가 하나 늘어납니다). 규칙은 소유자가 켭니다.
