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
| `just verify-fast` | Rust 테스트, 픽스처 볼트 전처리, 단위 테스트, 속성 테스트, 사이트 빌드. 브라우저 없음 | Linux, macOS |
| `just verify-content` | 빌드 결과의 내부 링크가 모두 실제 파일로 이어지는지 | Linux, macOS |
| `just verify` | 위 전부에 더해 교차 단위 no-JS 검사와 E2E 묶음 | macOS |
| `just verify-hig` | HIG 브라우저 검사 묶음 (약 1,350개, 20분쯤) | Mac (판정에는 아직 안 들어감) |

`just verify`가 병합 판정의 전체입니다. `just verify-fast`는 그 가운데 브라우저가 필요 없는 부분입니다.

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

`just verify`는 20분 안팎이 걸립니다. 빠르게 볼 때는 `just verify-fast`를 씁니다.

## 실패를 읽는 법

| 보이는 것 | 뜻 | 할 일 |
| --- | --- | --- |
| `check-node-version: ERROR: node … is running` | Node가 `.node-version`과 다름 | 적힌 버전으로 바꿈 |
| `MANUAL_WEB_ACCESSIBILITY_RECORD_INCOMPLETE` | 묶인 파일이나 도구 버전이 검토 기록과 다름 | 의도한 변경이면 변경 창에서 재검토. 아니면 묶인 파일을 건드린 변경을 되돌림 |
| `STARTUP_TEARDOWN_FAILED` (Linux) | E2E를 Linux에서 돌림 | E2E는 macOS에서만 판정 |
| `link-sweep`의 unexpected broken link | 빌드 결과에 끊긴 내부 링크 | 링크나 파일 이름을 고침. 일부러 둔 것이면 `site/scripts/crossunit/known-broken-links.json`에 선언 |
| 작업이 시작되지 않고 취소됨 ("not acquired by Runner") | GitHub가 macOS 러너를 배정하지 못함 | 다시 실행. 코드의 문제가 아님 |

실패한 테스트를 건너뛰거나 끄는 것으로 통과시키지 않습니다.

## 아직 판정에 들어가지 않은 것

- **HIG 검사 묶음.** GitHub의 macOS 러너에서 네 번 돌려 네 번 모두 실패했습니다(2026-12-22). 러너의 성능 수치와 WebKit 시간 초과가 원인이라 러너에서는 판정하지 않습니다. Mac의 야간 검증에 넣을지는 소유자가 정합니다. 그 전까지는 묶인 화면을 바꾼 PR에서 사람이 Mac에서 `just verify-hig`를 돌립니다.
- **야간 발행 경로.** Jenkins의 Verify 단계는 Rust, 단위, 속성 테스트만 돕니다. 이 문서의 판정과 별개이고, `Jenkinsfile`은 이 레시피를 부르지 않습니다.
- **필수 검사와 브랜치 규칙.** 판정이 안정적으로 통과하는 것을 본 뒤에 켭니다. 지금은 검사가 실패해도 병합이 막히지 않습니다.
