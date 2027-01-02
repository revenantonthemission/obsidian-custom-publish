# 바깥에서 보는 감시

사이트가 열리는지, 그리고 지금 열리는 사이트가 최근에 발행된 것인지를 Mac 밖에서 확인하는 구성입니다. 0단계 관문 2에 해당합니다([STATE.md](../ai/STATE.md)).

Mac 안에서 도는 지표와 로그, 기존 알림 규칙은 [observability-setup.md](observability-setup.md)에 있습니다. 이 문서는 그 바깥을 다룹니다.

## 왜 필요한가

지금까지의 확인은 모두 감시 대상 위에서 돌았습니다. 배포 후 점검은 발행이 성공했을 때만 그 끝에서 돌고, 지표는 Mac의 Alloy가 보냅니다. 그래서 발행이 아예 시작되지 못하거나 Mac이 꺼지면 보낼 것이 없어지고, 알림 규칙은 데이터가 없는 상태를 정상으로 읽었습니다. 2026년 10월부터 12월 사이에 야간 발행이 여러 주 동안 실패했는데도 알림이 오지 않았던 이유입니다.

바깥 감시는 두 가지 질문에 답합니다.

1. 지금 사이트가 열리는가. 10분 안에 알아야 합니다.
2. 열리는 사이트가 하루 안에 발행된 것인가. 26시간 안에 알아야 합니다.

## 구성

| 겹 | 무엇이 | 어디서 도나 | 무엇을 잡나 | 알림까지 | 알림이 가는 곳 |
| --- | --- | --- | --- | --- | --- |
| 기록 | `/build.json` | 발행할 때 Mac이 씀 | 그 자체로는 아무것도 잡지 않음. 아래 겹들이 읽는 근거 | | |
| 프로브 | HTTP 검사 | Grafana Cloud Synthetic Monitoring (Mac 밖) | 사이트가 안 열림: 서버 중단, 터널 끊김, Mac 꺼짐, 로그인 전 재시작 | 10분 이내 | Grafana의 Slack 연락처 |
| 발행 하트비트 | 발행과 점검이 끝날 때마다 보내는 신호 | Jenkins가 보내고, 하트비트 서비스가 침묵을 셈 | 발행이 26시간 동안 한 번도 성공하지 못함 | 26시간 | 하트비트 서비스의 알림(메일, 원하면 Slack) |
| 감시자 | `ops/watch/check-published-build.mjs` | GitHub Actions, 6시간마다 | 사이트는 열리지만 빌드가 오래됨, `/build.json`이 없음, 다른 브랜치의 빌드가 올라감 | 다음 실행에서. 예약은 6시간마다이지만 GitHub가 건너뛰면 더 늦음 | 감시자 하트비트로 전달 |
| 감시자 하트비트 | 감시자가 실행마다 보내는 신호 | 하트비트 서비스 | 감시자가 실패를 보고함, 또는 감시자 자체가 멈춤 | 실패는 즉시, 침묵은 24시간 | 하트비트 서비스의 알림 |

세 서비스(Grafana Cloud, 하트비트 서비스, GitHub)가 서로 다른 곳에서 돕니다. 하나가 멈춰도 나머지가 남고, 어느 것도 Mac 위에 있지 않습니다.

계획에서 고른 하트비트 서비스는 Healthchecks.io입니다. 스크립트는 주소 하나만 받으므로 같은 방식(`주소`로 성공, `주소/fail`로 실패)을 쓰는 다른 서비스로 바꿀 수 있습니다.

### 상태 (2027-01-02)

| 항목 | 상태 |
| --- | --- |
| `/build.json`을 쓰는 스크립트와 발행 경로의 호출 | 저장소에 있음. 야간 발행에서 쓰이는 것을 확인함(2026-12-27) |
| 감시자 스크립트와 예약 워크플로 | `main`에서 예약으로 돎(2027-01-01부터) |
| 하트비트 두 개와 GitHub 환경 `watch` | 소유자가 설정함(2027-01-02). 둘 다 신호가 나간 것을 실행 기록에서 봄 |
| 프로브, 알림 규칙 변경 | 소유자가 설정함(2027-01-02) |
| 경보 훈련 | 네 가지 모두 통과(2027-01-02). [기록](drills/2027-01-02.md) |
| 발행의 경고를 세어 발행 기록에 싣는 코드 (2026-12-26) | 저장소에 있음. 병합 뒤 첫 야간 발행에서 확인. 알림 규칙은 소유자가 더함(2027-01-02). 아래 "발행의 경고" |
| Mac의 디스크 여유 경보, Jenkins 프로세스 로그 회전 | 열려 있음. 아래 "남은 일" |

## `/build.json`

발행된 사이트가 어떤 커밋으로 언제 만들어졌는지를 적은 공개 파일입니다.

```json
{
  "schema": 1,
  "commit": "0123456789abcdef0123456789abcdef01234567",
  "ref": "main",
  "dirty": false,
  "builtAt": "2026-12-25T15:31:02Z"
}
```

| 칸 | 뜻 |
| --- | --- |
| `schema` | 형식 번호. 칸을 바꾸면 올립니다. |
| `commit` | 빌드한 커밋의 전체 해시 |
| `ref` | 빌드한 브랜치 이름. 알 수 없으면 `null` |
| `dirty` | 추적하는 파일이 커밋과 달랐으면 `true`. 이때는 커밋만으로 발행된 내용을 설명할 수 없습니다. |
| `builtAt` | 파일을 쓴 시각(UTC). 발행 직전입니다. |

- `site/scripts/write-build-info.mjs`가 `astro build` 뒤, 웹 루트로 복사하기 전에 `site/dist/build.json`으로 씁니다. 두 발행 경로가 모두 부릅니다: `Jenkinsfile`의 Deploy 단계와 `Justfile`의 `deploy-no-check`(배포 후 점검의 자동 복구도 이 레시피를 씁니다).
- 공개 파일이라 위 다섯 칸만 담습니다. 경로, 호스트 이름, 빌드 서버 정보는 넣지 않습니다. 단위 테스트가 이 조건을 확인합니다.
- 커밋을 읽지 못하면 스크립트가 실패하고 발행이 멈춥니다. 자기가 무엇인지 말하지 못하는 빌드는 올리지 않습니다.
- Astro 설정이나 `site/package.json`을 고치지 않고 따로 둔 이유는 두 파일이 수동 접근성 검토 기록에 묶여 있기 때문입니다([verification.md](verification.md)).
- 검증용 빌드(`just verify`, `test:e2e`)에는 이 파일이 없습니다. 발행 경로에서만 씁니다.

## 감시자

```bash
node ops/watch/check-published-build.mjs --origin https://rvnnt.dev
```

Node만 있으면 어느 기기에서든 돕니다. 의존성, 자격 증명, 저장소 상태가 필요 없습니다. 첫 화면과 `/build.json` 두 주소를 읽고, 결과 한 줄(JSON)을 표준 출력에, 요약을 표준 오류에 씁니다. 건강하면 0, 아니면 1, 사용법이 틀리면 2로 끝납니다.

| 옵션 | 뜻 |
| --- | --- |
| `--origin` | 볼 사이트. https만 받습니다(이 기기의 `http://127.0.0.1:8080`은 예외). |
| `--max-age-hours` | 발행된 빌드가 이보다 오래되면 실패. 기본 26(하루 한 번 발행에 여유 2시간) |
| `--expect-ref` | 빌드한 브랜치가 이 이름이 아니면 실패 |
| `--expect-commit` | 빌드한 커밋이 이 해시가 아니면 실패. 운영 빌드 대상을 바꾼 직후의 확인에 씁니다. |
| `--report-only` | 판정을 출력하되 항상 0으로 끝냄 |

### 판정과 할 일

| 판정 | 뜻 | 먼저 볼 것 |
| --- | --- | --- |
| `fresh` | 사이트가 열리고 빌드가 기한 안 | 없음 |
| `down` | 첫 화면이 200이 아님 (세 번 시도) | 530이나 1033이면 터널 또는 Mac. Mac에 로그인되어 있는지, `launchctl print gui/$UID/dev.rvnnt.blog`와 `dev.rvnnt.tunnel`. 순서는 [mac-mini-restore.md](mac-mini-restore.md) 2~3단계 |
| `missing` | 사이트는 열리는데 `/build.json`이 없음 | 마지막 발행이 이 파일을 쓰는 단계를 거쳤는지. Jenkins의 마지막 빌드 로그에서 `build-info:` 줄 |
| `invalid` | `/build.json`이 빌드 기록의 형식이 아님 | 주소가 다른 것을 돌려주는지(오류 화면, 확인 화면). `curl -s https://rvnnt.dev/build.json` |
| `stale` | 빌드가 기한보다 오래됨: 발행이 멈춤 | Jenkins의 마지막 빌드가 어느 단계에서 끝났는지. `~/Library/Logs/obsidian-blog/checks.jsonl`의 마지막 줄 |
| `clock` | 빌드 시각이 미래 | Mac의 시계 |
| `wrong-ref` | 기대한 브랜치의 빌드가 아님 | Jenkins 작업의 브랜치 지정. 자동 복구가 되돌린 빌드인지 |
| `wrong-commit` | 기대한 커밋이 아님 | 위와 같음 |
| `dirty` | 커밋에 없는 변경이 섞인 빌드 | 누가 작업 폴더에서 직접 발행했는지. 다음 야간 발행이 덮어씁니다. |

운영 사이트를 살필 때는 이 스크립트나 `curl`을 씁니다. `just deploy`와 `site/scripts/post-deploy-check.mjs`는 점검용이 아닙니다. 볼트에 발행일을 쓰고, 실패하면 되돌리기와 재배포를 합니다.

### 예약 실행

`.github/workflows/watch.yml`이 6시간마다(UTC 00:17, 06:17, 12:17, 18:17) 감시자를 돌리고 결과를 감시자 하트비트에 알립니다.

- GitHub는 기본 브랜치(`main`)에 있는 워크플로 파일만 예약 실행합니다. `develop`에 병합한 것만으로는 돌지 않습니다.
- 정각을 피한 것은 GitHub가 정각에 몰린 예약 실행을 늦추거나 빠뜨리기 때문입니다. 그래도 늦거나 빠집니다. `main`에 올라간 뒤(2027-01-01 00:40 UTC) 2027-01-01 21:11 UTC까지 예약 시각이 세 번(06:17, 12:17, 18:17) 지났는데, 실행은 14:55 UTC에 한 번뿐이었습니다. 그래서 감시자 하트비트는 주기와 유예를 12시간씩으로 둡니다. 전에 적어 둔 6시간과 3시간이면 GitHub가 한 번 건너뛸 때마다 잘못된 경보가 울립니다. 늘려도 사이트가 내려간 것(프로브)과 발행이 멈춘 것(발행 하트비트)을 아는 시간은 그대로입니다. 나쁜 상태를 본 감시자는 그 실행에서 바로 `fail`을 보내므로 이 경보도 유예를 기다리지 않습니다. 늦어지는 것은 감시자 자신이 멈춘 것을 아는 시간이고, 하루입니다.
- 공개 저장소에서 60일 동안 활동이 없으면 GitHub가 예약 워크플로를 끕니다. 이때는 감시자 하트비트가 침묵을 알립니다. Actions 화면의 watch 워크플로에서 **Enable workflow**를 누르면 다시 돕니다.
- 감시자 파일을 고치는 PR에서는 한 번 돌려 보고 결과만 적습니다(`dry-run` 작업). 판정하지 않고, 비밀도 쓰지 않습니다.
- 워크플로의 `WATCH_EXPECT_REF`는 `main`입니다. 다른 브랜치의 빌드가 운영에 올라가 있으면 감시자가 `wrong-ref`로 실패합니다. 이 값은 `main`에 올라간 뒤부터 쓰이므로, 처음 올린 날에는 Jenkins 작업의 브랜치도 함께 바꿉니다([promotion.md](promotion.md)의 "처음 한 번").

## 하트비트

`ops/watch/ping-heartbeat.sh ok` 또는 `fail`이 하트비트 주소로 신호를 보냅니다. 주소를 아는 사람은 경보를 잠재울 수 있으므로 주소는 비밀입니다. 인자로 받지 않고, 출력하지 않고, 저장소에 두지 않습니다.

| 하트비트 | 보내는 쪽 | 주소가 있는 곳 | 기대 주기 / 유예 |
| --- | --- | --- | --- |
| 발행 | `Jenkinsfile` Deploy 단계의 마지막 줄. 배포 후 점검이 통과한 뒤에만 | Mac의 `~/.config/obsidian-blog/publish-heartbeat.url` (권한 600, 첫 줄) | 1일 / 2시간 |
| 감시자 | `watch.yml`의 마지막 단계 | GitHub 환경 `watch`의 비밀 `WATCH_HEARTBEAT_URL` | 12시간 / 12시간 |

- 주소가 없으면 스크립트는 "not configured, skipped"라고 쓰고 0으로 끝납니다. 그래서 설정 전에도 발행과 감시자가 그대로 돕니다.
- 하트비트 서비스에 닿지 못해도 0으로 끝납니다. 감시가 발행을 막지 않게 하기 위해서입니다.
- https가 아닌 주소는 보내지 않습니다.
- 자동 복구가 돌았거나 점검이 실패한 발행은 신호를 보내지 않습니다. 26시간 뒤에 경보가 울리는 것이 맞습니다.

비밀의 목록(이름, 권한, 만료일, 쓰는 곳)은 값 없이 비공개 저장소에 둡니다. 이 저장소에는 위 표의 "어디에 있는지"까지만 적습니다.

## 발행의 경고

발행은 경고가 있어도 이어집니다. 야간 발행은 아무도 로그를 읽지 않는 채로 돕니다. 그래서 경고는 종류별로 세어 발행 기록에 남기고, 0이 아닌 날을 알림으로 받을 수 있게 합니다. 주석이 어긋나게 적힌 노트의 경고는 소유자가 그렇게 받기로 정했습니다(2026-12-26, [문법 계약 문서](../authoring/obsidian-syntax.md)의 "소유자가 정한 것").

### 흐름

1. 전처리기가 경고를 낼 때마다 종류별로 셉니다(`preprocessor/src/warnings.rs`). 경고 문장은 전과 같이 표준 오류에 찍힙니다.
2. 성공한 실행의 마지막에 출력 폴더에 `run-report.json`을 씁니다(발행 경로에서는 `content/run-report.json`). 사이트는 이 파일을 읽지 않고, 발행되지도 않습니다.
3. 배포 후 점검(`site/scripts/post-deploy-check.mjs`)이 그 파일을 읽어, H1~H3의 줄과 같은 시각으로 `checks.jsonl`에 종류마다 한 줄씩 덧붙입니다. `Jenkinsfile`과 `Justfile`은 바꾸지 않았습니다. 점검 스크립트가 자기가 놓인 저장소의 `content/`를 읽습니다(`--run-report <경로>`로 바꾸고 `--no-run-report`로 끕니다).
4. Alloy가 그 줄을 지금 설정 그대로 Loki로 보냅니다. 다른 줄과 같이 `check`, `origin`, `status` 레이블이 붙습니다.

`run-report.json`은 이렇게 생겼습니다.

```json
{
  "schema": 1,
  "warnings": {
    "attachment": 0,
    "diagram": 0,
    "draft-link": 0,
    "embed": 0,
    "heading": 0,
    "hidden-rest": 2,
    "plugin-syntax": 1,
    "source": 0
  },
  "syntax_gaps": {
    "d18": { "notes": 0, "places": 0 },
    "r01": { "notes": 12, "places": 40 }
  }
}
```

`syntax_gaps`는 사이트가 Obsidian과 다르게 그리는 문법이 글 몇 편, 몇 곳에 쓰였는지입니다(위 예시는 열일곱 줄 가운데 둘만 적었습니다). 고칠 순서를 정하려는 수이고 경고가 아닙니다. 배포 후 점검은 이 칸을 읽지 않으므로 발행 기록에 실리지 않습니다. 자세한 것은 [문법 계약 문서](../authoring/obsidian-syntax.md)의 "실제 글에서 쓰는 수"에 있습니다.

발행 기록의 줄은 이렇게 생겼습니다.

```json
{"timestamp":"2026-12-27T15:31:40.000Z","target":"hidden-rest:build","check":"hidden-rest","origin":"build","status":"warn","count":2,"note":"빌드 경고 2건"}
```

| 칸 | 뜻 |
| --- | --- |
| `check` | 경고의 종류. 아래 표의 이름 |
| `origin` | 언제나 `build`. 사이트를 본 줄(`local`, `public`)과 가르는 칸입니다 |
| `status` | 0건이면 `pass`, 1건 이상이면 `warn`. 보고서를 읽지 못하면 `fail` |
| `count` | 그 종류의 경고 줄 수 |

### 종류

| `check` | 무엇을 세나 | 0이 아닐 때 Jenkins 로그에서 찾을 줄 |
| --- | --- | --- |
| `hidden-rest` | 주석이 어긋나게 적혀, 어느 줄부터 끝까지 숨긴 노트의 수 | `hid the rest of the note`. 노트와 줄 번호, 이유가 적혀 있습니다. 그 주석을 고치면 사라집니다 |
| `plugin-syntax` | 플러그인 표기가 있는 노트와 표기의 쌍 | `plugin syntax:`. 그대로 둘지는 글쓴이가 정합니다 |
| `draft-link` | `Drafts`의 초안으로 가는 링크. 노트 하나가 링크를 적은 꼴 하나마다 한 줄 | `link to a draft:`. 고칠 것이 아닙니다. 초안을 발행하면 링크가 이어지고 줄이 사라집니다([문법 계약 문서](../authoring/obsidian-syntax.md)의 "초안으로 가는 링크") |
| `embed` | 링크로 남긴 임베드 | `left as a link` |
| `heading` | 노트에 없는 제목을 가리킨 링크와 임베드 | `heading '…' not found in '…'` |
| `attachment` | 찾지 못했거나 복사하지 못한 첨부 | `attachment not found`, `failed to copy image` |
| `source` | 읽을 때의 경고: 건너뛴 심볼릭 링크, 슬러그가 같은 두 글, YAML이 아닌 머리말, 닫지 않은 코드 펜스 | `skipped symbolic link`, `slug collision`, `malformed YAML frontmatter`, `unclosed code fence` |
| `diagram` | 파일을 쓰지 못했거나 그리지 못한 다이어그램. 그리지 못하면 발행이 실패하므로 기록에 남는 값은 보통 0입니다 | `rendering failed`, `failed to write` |
| `run-report` | 보고서를 읽지 못했을 때만 생기는 줄입니다. `status`가 `fail`이고 수는 없습니다 | 전처리기가 끝까지 돌았는지, `content/run-report.json`이 있는지 |

알아 둘 것:

- **수는 경고 줄의 수입니다.** 다른 노트가 임베드한 글의 경고는 임베드한 노트에서도 한 번 더 나오므로, 같은 경고가 두 줄일 수 있습니다. 0인지 아닌지가 신호이고, 크기는 대강의 값입니다. `hidden-rest`는 노트마다 한 줄이라 노트의 수와 같고, `plugin-syntax`는 노트와 표기의 쌍마다 한 줄입니다.
- **기록에는 수와 정해진 낱말만 실립니다.** 노트 이름, 경로, 본문은 싣지 않습니다. 기록이 Grafana Cloud로 나가기 때문입니다. 어느 노트인지는 Mac에 남는 Jenkins 로그의 경고 줄이 알려 줍니다. 점검 스크립트는 보고서에서 종류 이름의 꼴(소문자, 숫자, `-`)과 0 이상의 정수만 받습니다.
- **`draft-link`는 0이 아닌 것이 보통입니다.** 초안에 링크를 먼저 걸어 두고 쓰는 볼트에서는 매일 같은 수가 남습니다(2026-12-27에 실제 볼트에서 센 것으로 106줄). 이 줄의 `status`는 그래서 매일 `warn`이고, `post_deploy_check_result{check="draft-link"}`는 매일 0입니다. 알림 규칙에 넣지 않습니다. `check`를 가리지 않고 게이지 전체를 보는 규칙이나 패널이 계정에 있으면 이 줄 때문에 매일 걸리므로, 그 규칙에 `check`를 적어 줍니다.
- **경고는 발행의 성패를 바꾸지 않습니다.** 보고서를 읽지 못해도 배포 후 점검의 결과는 그대로이고, 자동 복구도 돌지 않습니다.
- **기존 규칙과 SLO의 판정은 그대로입니다.** A1, A2, A7과 `just slo-report`의 S3, S4, S6은 `check`가 H1~H3인 줄만, A3은 `origin`이 `public`인 줄만 봅니다. 새 줄은 어느 쪽에도 걸리지 않습니다(테스트가 봅니다). 달라지는 것은 둘입니다. SLO 보고가 적는 "레코드" 수가 늘고, `post_deploy_check_result` 게이지에 종류마다 시계열이 하나씩 더 생깁니다(경고가 없으면 1, 있으면 0). 계정의 규칙이나 패널 가운데 `check`를 고르지 않고 이 게이지 전체를 보는 것이 있다면, 경고가 있는 날 0인 시계열이 거기에 걸립니다. Alloy의 설정은 바꾸지 않습니다(`ops/alloy/checks-jsonl.alloy`는 머리 주석만 고쳤습니다).
- **발행일을 새로 적은 날에도 수가 같습니다.** 그런 날은 볼트를 두 번 읽습니다. 두 번째 읽기는 첫 읽기가 낸 경고를 다시 내지 않고, 두 읽기 사이에 새로 생긴 경고만 냅니다. 전에는 읽을 때의 경고가 그런 날 두 번씩 찍혔습니다.
- **`warning:`으로 시작하는 줄만 셉니다.** 사이트 페이지 폴더가 없거나 비었을 때의 `notice:` 줄과, 발행을 멈추는 `PUB…`으로 시작하는 줄은 세지 않습니다. 발행이 멈추면 보고서도 발행 기록의 줄도 생기지 않고, 그날은 하트비트가 오지 않아 알림이 갑니다.
- **보고서는 자기가 놓인 `content/`의 것입니다.** 전처리기가 `content/`를 쓸 때마다 함께 새로 씁니다. 쓰기 전에 멈춘 실행(검사에 걸린 볼트)은 앞의 `content/`와 보고서를 그대로 두고, 쓰기 시작한 뒤에 실패한 실행(그리지 못한 다이어그램)은 보고서를 남기지 않습니다. 야간 발행과 `just deploy`는 점검 직전에 전처리기를 돌리므로 그날의 수가 실립니다. 점검 스크립트만 따로 돌리면 그때 `content/`에 있는 보고서를 읽습니다.
- **새 경고는 `warnings::warn`으로 냅니다.** 전처리기에서 `eprintln!`으로 직접 찍은 경고는 세어지지 않습니다. 종류를 더하면 `warnings.rs`의 `Kind`와 위 표에 함께 적습니다.

### 지키는 장치

| 장치 | 보는 것 |
| --- | --- |
| `preprocessor/src/warnings.rs`의 단위 테스트 | 종류의 이름, 세기, 다시 읽을 때 이미 낸 줄은 내지 않고 새 줄은 냄 |
| `preprocessor/tests/run_report_test.rs` | 실제 실행 파일로: 보고서의 글자, 경고 줄마다 한 번 세어짐, 발행일을 적는 실행에서도 한 번(`stamping_order_test.rs`는 건너뛴 링크를 봄), 쓰기 전에 멈춘 실행은 앞의 보고서를 건드리지 않고 쓰다가 실패한 실행은 보고서를 남기지 않음, 보고서에 노트 이름이 없음, 목록 파일(manifest)에 들지 않음 |
| `site/tests/unit/syntax-contract.test.ts` | 문법 시험 볼트 전체를 발행했을 때 찍힌 경고 줄의 수와 보고서의 합이 같음 |
| `site/tests/unit/post-deploy-check.test.ts` | 보고서 읽기(깨진 꼴 16가지), 줄 만들기, H1~H3의 줄과 섞이지 않음, 보고서가 없어도 점검 결과는 기록됨 |
| `site/tests/unit/run-report.test.ts` | 실제 전처리기가 쓴 보고서를 점검 스크립트의 함수가 읽어 줄을 만듦. 줄에 노트 이름이 없음 |
| `site/tests/unit/slo-report.test.ts` | 새 줄이 있어도 S3, S4, S6의 판정이 같음 |

## 발행이 글 때문에 멈췄을 때

글에 적힌 것 때문에 전처리기가 발행을 멈추는 경우가 있습니다. 전처리기가 `PUB`으로 시작하는 줄을 내고 종료 코드 1로 끝납니다. 2026-12-26부터는 없는 노트로 가는 링크(PUB010)와 사이트가 보여 줄 수 없는 표기(PUB011)도 여기에 듭니다. 소유자가 그렇게 정했습니다([문법 계약 문서](../authoring/obsidian-syntax.md)의 "발행을 멈추는 것"). 링크 하나의 오타로도 그날의 발행이 멈춥니다.

### 무슨 일이 생기나

- Jenkins의 Preprocess 단계가 실패합니다. Build Site와 Deploy 단계는 돌지 않습니다.
- 사이트는 앞의 발행 그대로입니다. 그날 고친 다른 글도 나가지 않습니다. `/build.json`의 시각이 바뀌지 않습니다.
- 볼트에는 날짜가 쓰이지 않습니다. 검사는 날짜를 쓰기 전에 돕니다.
- 발행 기록(`checks.jsonl`)에 그날의 줄이 생기지 않고, 발행 하트비트가 가지 않습니다.

### 무엇으로 알게 되나

멈춘 그 밤에 오는 알림은 없습니다. 아래 셋이 "발행이 없었다"는 것으로 알립니다.

| 신호 | 언제 | 조건 |
| --- | --- | --- |
| 발행 하트비트의 침묵 | 앞의 발행에서 26시간 뒤 | 소유자가 하트비트를 설정한 뒤("소유자가 설정할 것" 1번) |
| 알림 규칙 "발행 확인 기록 없음" | 26시간 동안 기록이 없을 때 | 소유자가 규칙을 더한 뒤(같은 절 4번) |
| 감시자의 `stale` 판정 | 발행된 빌드가 26시간보다 오래됐을 때 | 감시자의 예약 실행이 도는 동안(워크플로가 `main`에 있어야 합니다). 판정은 Actions의 실패한 실행과 감시자 하트비트로 옵니다 |

그래서 멈춘 것을 아는 데 하루쯤 걸립니다. 더 빨리 알려면 Jenkins가 실패로 끝날 때 `ops/watch/ping-heartbeat.sh fail`을 보내게 하면 됩니다. 야간 발행 경로(`Jenkinsfile`)를 바꾸는 일이라 따로 올립니다("남은 일").

### 어디를 보나

1. Jenkins의 마지막 빌드 콘솔에서 `PUB`으로 시작하는 줄을 찾습니다. 줄마다 코드, 노트의 경로, 무엇이 걸렸는지가 있습니다. 걸린 것은 한 번에 모두 나옵니다.
2. 코드의 뜻을 봅니다. PUB010과 PUB011은 [문법 계약 문서](../authoring/obsidian-syntax.md)의 "발행을 멈추는 것"에, PUB001부터 PUB009는 [harness/rules/preprocessor.md](../../harness/rules/preprocessor.md)에 있습니다.
3. 볼트에서 그 노트를 고칩니다. 고치는 법은 같은 문서의 "걸렸을 때 고치는 법"에 있습니다.
4. 같은 문서의 "미리 세어 보기"를 Mac에서 돌려 `PUB` 줄이 없고 `Writing output`이 1인지 확인합니다. 날짜를 쓰지 않고 임시 폴더로 발행해 보는 명령입니다. 종료 코드 1은 다른 이유로도 나므로, 읽는 법은 그 절의 표를 따릅니다.
5. 다음 야간 발행을 기다리거나, 소유자가 Jenkins에서 빌드를 한 번 돌립니다.

콘솔의 `PUB` 줄에는 노트의 경로와 링크에 적은 이름이 들어 있습니다. 공개 저장소의 PR이나 이슈에 옮겨 적지 않습니다.

## 발행이 검증 때문에 멈췄을 때

야간 작업은 볼트를 읽기 전에 `just verify`를 돌립니다. 브라우저 검사까지 든 전체 검증입니다([verification.md](verification.md)의 "Mac의 야간 판정"). 여기서 하나라도 실패하면 그날의 발행이 멈춥니다. 글이 원인이 아닙니다. `develop`에 병합된 코드가 원인이거나, 그 시각의 Mac이 느려 테스트가 시간 제한에 걸린 것입니다(2026-12-31에 한 번. [verification.md](verification.md)의 그날 기록).

### 무슨 일이 생기나

- Jenkins의 Verify 단계가 실패합니다. Preprocess, Build Site, Deploy 단계는 돌지 않습니다. 45분 안에 끝나지 않으면 "중단됨"으로 끝납니다.
- 사이트는 앞의 발행 그대로입니다. `/build.json`의 시각이 바뀌지 않습니다.
- 볼트를 읽기 전이라 날짜가 쓰이지 않습니다.
- 발행 기록에 그날의 줄이 생기지 않고, 발행 하트비트가 가지 않습니다. 알게 되는 길은 위 "발행이 글 때문에 멈췄을 때"의 표와 같습니다.

### 어디를 보나

1. Jenkins의 마지막 빌드에서 실패한 단계가 Verify인지 봅니다. Preprocess라면 위 절입니다. Jenkins에 로그인하지 않고 Mac의 터미널에서 볼 수도 있습니다. 아래 묶음은 마지막 빌드의 기록에서 지나간 단계와 오류 줄만 뽑습니다. 읽기만 합니다.

   ```zsh
   J="$HOME/.jenkins/jobs/obsidian-blog-develop/builds"; N=$(ls "$J" | grep -E '^[0-9]+$' | sort -n | tail -1); L="$J/$N/log"
   perl -pe 's/\e\[8m.*?\e\[0m//g' "$L" | grep -a -E 'Pipeline\] \{ \(|check-node-version|check-harness|command not found|errorCode|recipe .* failed|Timeout|timed out in|Duration |exit code|Finished: |FAIL|[0-9]+ (passed|failed)|ERROR' | cut -c1-200 | tail -40
   ```

   뒤 단계의 이름도 찍히지만, 실패한 단계 뒤의 것은 건너뛴 것입니다.
2. 콘솔의 끝에서 무엇이 실패했는지 읽습니다. 읽는 법은 [verification.md](verification.md)의 "실패를 읽는 법"에 있습니다. `check-node-version: ERROR`는 Jenkins의 PATH에 있는 Node가 `.node-version`과 다르다는 뜻이고, `just: command not found`는 PATH에 `just`가 없다는 뜻입니다. 둘 다 코드가 아니라 Mac의 설정입니다([mac-mini-restore.md](mac-mini-restore.md)). `verify-harness` 레시피가 실패했는데 터미널과 Actions에서는 통과한다면, Jenkins의 작업 폴더에 git이 무시하지 않는 파일이 있는 것입니다([verification.md](verification.md)의 "작업 폴더에 남는 것과 검사").
3. 테스트가 실패했다면 같은 커밋을 Mac의 새 사본에서 `just verify`로 돌려 다시 나는지 봅니다. 다시 나면 고치는 PR을 올리거나 원인이 된 PR을 되돌립니다. 병합은 소유자가 합니다.
4. 다시 나지 않으면 그 밤만의 흔들림입니다. 날짜와 실패한 검사의 이름을 [verification.md](verification.md)의 "아직 확인하지 못한 것"에 적습니다. 테스트를 끄거나 건너뛰지 않습니다.
   - 실패가 모두 시간 초과(`timed out in`)이고 값이 틀린 단언이 없으면 그 시각의 Mac이 느렸던 것입니다. 기록의 `Duration` 줄을 평소 값과 견줍니다. 단위 테스트는 평소 13초에서 20초, 속성 테스트는 34초쯤입니다(2026-12-31 기준). 그 시각에 Mac에서 무엇이 돌고 있었는지 봅니다. 시간 제한을 늘리는 것은 검사를 느슨하게 하는 변경이라 소유자의 승인이 따로 필요합니다.
5. 다음 야간 발행을 기다리거나, 소유자가 Jenkins에서 빌드를 한 번 돌립니다.

콘솔에는 Mac의 경로가 찍힙니다. 공개 저장소의 PR이나 이슈에 옮겨 적지 않습니다.

## 소유자가 설정할 것

계정 로그인과 주소 발급이 필요해 소유자가 직접 합니다. 순서대로 하면 됩니다. 화면 이름은 2026-12 기준이며 달라졌으면 가까운 이름을 고릅니다.

### 1. 하트비트 두 개 (Healthchecks.io)

1. 계정을 만들고 2단계 인증을 켭니다. 무료 플랜은 검사 20개까지입니다.
2. 검사 `publish`: Period 1 day, Grace Time 2 hours.
3. 검사 `watch`: Period 12 hours, Grace Time 12 hours.
4. 알림 받을 곳을 확인합니다. 기본은 계정 메일입니다. Slack으로도 받으려면 Integrations에서 Slack을 더합니다.
5. `publish`의 핑 주소를 복사한 뒤 Mac에서 주소를 파일에 넣습니다. 한 번만 실행합니다. 마지막 줄이 클립보드를 비우므로, 다시 실행하면 빈 내용이 주소를 덮습니다.

   ```zsh
   mkdir -p ~/.config/obsidian-blog && chmod 700 ~/.config/obsidian-blog
   (umask 077; pbpaste > ~/.config/obsidian-blog/publish-heartbeat.url)
   pbcopy < /dev/null
   ```

6. 저장소 폴더로 옮긴 뒤(`cd`) 신호를 한 번 보냅니다. 스크립트를 최신 `develop`에서 읽어 실행하므로, 그 폴더의 사본이 오래되어 스크립트가 없어도 됩니다. 사본의 파일은 바뀌지 않습니다. 이 줄은 몇 번을 실행해도 됩니다.

   ```zsh
   git fetch origin develop && git show FETCH_HEAD:ops/watch/ping-heartbeat.sh | HEARTBEAT_URL_FILE=~/.config/obsidian-blog/publish-heartbeat.url bash -s ok
   ```

   `heartbeat: sent (ok)`가 나오고 Healthchecks의 `publish`가 초록으로 바뀌면 됩니다. `not configured, skipped`이면 파일이 비었거나 없는 것이고, `not https, skipped`이면 다른 것이 복사된 것입니다. 둘 다 주소를 다시 복사해 5번부터 합니다. 주소를 터미널에 직접 치지 않는 것은 셸 기록에 남기지 않기 위해서입니다.

### 2. GitHub 환경 `watch`

1. 저장소 Settings → Environments → **New environment** → 이름 `watch`.
2. **Deployment branches and tags**를 **Selected branches and tags**로 바꾸고 `main`만 더합니다. 다른 브랜치의 워크플로가 이 환경의 비밀을 읽지 못하게 하는 설정입니다.
3. **Environment secrets** → **Add environment secret** → 이름 `WATCH_HEARTBEAT_URL`, 값은 `watch` 검사의 핑 주소.
4. 워크플로가 `main`에 올라간 뒤 Actions → watch → **Run workflow**로 한 번 돌려 `heartbeat: sent (ok)`를 확인합니다.

순서를 지킵니다. 2번(브랜치 제한)을 하기 전에 3번(비밀)을 넣지 않습니다.

### 3. 프로브 (Grafana Cloud Synthetic Monitoring)

1. Grafana Cloud → Testing & synthetics → Synthetics → Checks → **New check** → API Endpoint → HTTP.
2. 대상은 `https://rvnnt.dev/build.json`(이 파일이 발행되기 전에는 `https://rvnnt.dev/`), 주기 2분, 프로브 위치 2곳(가까운 곳 하나, 먼 곳 하나).
3. 성공 조건: 상태 200. `/build.json`을 볼 때는 본문이 `"schema":\s*1`과 맞는지도 넣습니다.
4. 검사별 알림(Per-check alerts)에서 **Failed checks**를 켭니다: 5분 안에 3번 실패. 인증서 만료(TLS certificate expiration) 14일도 켭니다.
5. 알림이 기존 Slack 연락처로 가는지 검사의 **Notify** 줄에서 확인합니다. 프로브의 알림은 다른 규칙처럼 연락처를 직접 고르지 않고 알림 정책(Notification policies)을 따릅니다. Slack이 아니면 Alerting → Notification configuration → Notification policies에서 `namespace = synthetic_monitoring` 조건의 정책을 만들거나 고쳐 Slack 연락처를 고릅니다. 첫 훈련(2027-01-02)에서는 이메일로 갔습니다.

무료 플랜의 한도는 한 달 API 검사 100,000회입니다. 위 설정은 2곳 × (43,200분 ÷ 2분) = 43,200회를 씁니다. HTTP 검사는 페이지의 스크립트를 실행하지 않으므로 방문 집계에 잡히지 않습니다.

### 4. 알림 규칙: 데이터 없음을 경보로

[observability-setup.md](observability-setup.md)의 규칙 표에 아래를 더하거나 고칩니다.

| 규칙 | 데이터 소스 | 쿼리 | 조건 | 데이터 없음 |
| --- | --- | --- | --- | --- |
| Alloy 자체 감시 (있던 규칙) | Prometheus | `up` | `IS BELOW 1` | **Alerting**으로 되어 있는지 확인 |
| 발행 확인 기록 없음 (새 규칙) | Loki | `sum(count_over_time({job="obsidian-blog-checks"} [26h]))` | `IS BELOW 1` | **Alerting** |

두 번째 규칙은 값이 있으면 언제나 정상이고, 26시간 동안 점검 기록이 한 줄도 없을 때만 "데이터 없음"으로 울립니다. 발행 하트비트와 같은 것을 다른 서비스에서 한 번 더 보는 규칙입니다. A1, A2는 Alloy를 다시 시작하면 다음 발행까지 값이 비므로 지금처럼 Normal로 둡니다.

새 규칙의 "데이터 없음"은 고르지 않으면 No Data이고, 조회 결과가 비면 `DatasourceNoData`라는 이름의 알림이 옵니다. 어느 규칙인지는 알림의 `rulename`에 있습니다. 위의 두 규칙과 5번의 규칙은 표와 아래에 적은 값으로 바꿔 둡니다.

### 5. 알림 규칙: 숨긴 글 경고

주석이 어긋나게 적힌 노트가 있는 발행을 알림으로 받는 규칙입니다. 저장소는 수를 발행 기록까지 남기고, 알림은 이 규칙을 더해야 옵니다. 폴더와 연락처는 A3과 같게 둡니다.

- 데이터 소스: Loki
- 조건: `WHEN last() OF A IS ABOVE 0`
- 데이터 없음: **Normal**. 경고가 없는 날은 맞는 줄이 없어 값이 비기 때문입니다.
- 쿼리:

  ```logql
  sum by (check) (count_over_time({job="obsidian-blog-checks", origin="build", check=~"hidden-rest|run-report", status!="pass"} [26h]))
  ```

알아 둘 것:

- `run-report`를 함께 넣은 것은 보고서를 읽지 못한 날을 "경고 없음"으로 읽지 않기 위해서입니다.
- 경고가 있는 발행이 한 번 있으면, 그 줄이 26시간 창을 벗어날 때까지 울립니다. 노트를 고쳐 다음 발행이 0건으로 끝나도 앞의 줄이 창에서 빠질 때까지 남습니다.
- 다른 종류도 받으려면 `check=~"…"`에 이름을 더합니다. `plugin-syntax`를 넣을지는 소유자가 정합니다. 글에 플러그인 표기를 일부러 둔 볼트라면 매일 울립니다.
- 알림에는 `check` 레이블이 붙어, 숨긴 글 경고인지 보고서를 읽지 못한 것인지 알 수 있습니다. 수를 보려면 Explore에서 `{job="obsidian-blog-checks", origin="build", status!="pass"}`를 봅니다. 줄마다 `count`에 수가 있습니다.
- 쿼리는 A3과 같은 꼴로 적었습니다. 레이블을 고르는 연산자(`=~`는 값 전체와 맞아야 함, `!=`)는 Loki의 문서에서 확인했고, Grafana에서 돌려 보지는 못했습니다. 병합 뒤 첫 야간 발행의 줄이 Loki에 보이면 그때 확인합니다.

## 경보 훈련

설정이 끝나면 한 번 하고, 구성이 바뀌면 다시 합니다. 결과는 `docs/ops/drills/YYYY-MM-DD.md`에 아래 양식으로 남깁니다. 주소와 계정 이름은 적지 않습니다.

| # | 상황 | 만드는 법 | 통과 기준 | 되돌리는 법 |
| --- | --- | --- | --- | --- |
| 1 | 서버 중단 | `launchctl bootout gui/$UID/dev.rvnnt.blog` | 10분 안에 Slack 알림 | `launchctl bootstrap gui/$UID ~/Library/LaunchAgents/dev.rvnnt.blog.plist` |
| 2 | 발행 실패 신호 | "하트비트 두 개"의 6번 명령에서 맨 끝의 `ok`를 `fail`로 바꿔 실행 | 몇 분 안에 하트비트 알림 | 같은 명령을 `ok`로 |
| 3 | 감시자 실패 | Actions → watch → Run workflow를 서버가 내려간 동안(1번 중에) 실행 | 감시자가 `down`으로 끝나고 하트비트 알림 | 1번을 되돌린 뒤 다시 실행해 `fresh` 확인 |
| 4 | 로그인 없는 재시작 | Mac을 재시작하고 로그인하지 않음 | 10분 안에 Slack 알림. 로그인한 뒤 사이트가 다시 열리기까지 걸린 시간을 적음 | 로그인 |

26시간 침묵 자체는 기다려서 확인하지 않습니다. 2번이 알림 경로를 확인하고, 침묵을 세는 일은 하트비트 서비스가 합니다.

```markdown
# 경보 훈련 YYYY-MM-DD

| # | 시작 (KST) | 알림 도착 (KST) | 걸린 시간 | 알림이 온 곳 | 복구 (KST) | 통과 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | | | | | | |
| 2 | | | | | | |
| 3 | | | | | | |
| 4 | | | | | | |

달랐던 점과 고칠 것:
```

## 확인한 것과 아직 확인하지 못한 것

| 항목 | 상태 |
| --- | --- |
| 스크립트의 동작 | 테스트로 확인. `just verify-fast`가 `ops/watch/`의 테스트 20개와 `site/tests/unit/write-build-info.test.ts`를 돌립니다. |
| 감시자가 실제 사이트를 읽는가 | 2026-12-25 17:26 KST에 클라우드 컨테이너에서 한 번 실행: 첫 화면 200, `/build.json` 404, 판정 `missing`(아직 발행 전이라 맞는 결과) |
| GitHub 러너에서도 읽히는가 | 이 변경의 PR에서 `dry-run` 작업으로 확인 |
| Jenkins에서 `/build.json`이 쓰이는가 | 확인함. 2026-12-27 야간 발행 뒤 사이트 밖(클라우드 컨테이너)에서 읽으니 200, 형식 번호 1, `ref`는 `develop`, 커밋은 그날 `develop`의 머리였습니다. 감시자를 읽기만 하는 방식으로 돌린 판정은 `fresh`였습니다. 2027-01-02에 빌드 대상을 `main`으로 바꾼 뒤의 발행에서는 `ref`가 `main`, 커밋이 `main`의 머리였고, `--expect-ref main`을 준 판정도 `fresh`였습니다. |
| 감시자가 예약대로 도는가 | 돌지만 드문드문합니다. 2027-01-01 14:55 UTC에 첫 예약 실행이 `main`에서 돌았고 판정은 `fresh`였습니다(하트비트는 아직 설정되지 않아 보내지 않음). 그 앞뒤의 예약 시각 둘에는 2027-01-01 21:11 UTC까지 실행이 없었습니다. 하루도 안 되는 동안 본 것이라, 더 쌓이면 다시 읽습니다 |
| 환경의 브랜치 제한이 `deployment: false`에서도 지켜지는가 | 지켜집니다. 2027-01-02에 소유자가 `develop`에서 watch를 실행하니 환경의 규칙에 막혀 한 단계도 돌지 않고 실패했습니다. 같은 날 `main`에서 직접 실행한 것은 비밀을 읽어 신호를 보냈습니다. |
| 하트비트의 신호가 나가는가 | 나갑니다(2027-01-02). `publish`는 Mac에서 직접 한 번, `watch`는 `main`의 실행에서 `heartbeat: sent (ok)`. 발행이 스스로 보내는 것은 그날 20:07 KST의 발행에서 봤습니다. 실패 신호에 알림이 오는 것은 경보 훈련에서 봤습니다 |
| 프로브가 서버 중단을 10분 안에 알리는가 | 알립니다. [2027-01-02 훈련](drills/2027-01-02.md)에서 두 번 |
| 경고의 수가 발행 기록에 실리는가 | 테스트로 확인: 실제 전처리기가 쓴 보고서를 배포 후 점검의 함수가 읽어 줄을 만듭니다(`site/tests/unit/run-report.test.ts`). 실제 `checks.jsonl`의 줄은 병합 뒤 첫 야간 발행에서 확인 |
| 새 줄이 Loki에서 `origin="build"`로 보이는가, 숨긴 글 경고 규칙이 울리는가 | 미확인. Alloy 설정은 그대로이고 같은 JSON 칸을 씁니다. 소유자가 규칙을 더함(2027-01-02). 그날 새벽 발행에는 이 경고가 0건이어서 울리는 것은 못 봄 |
| 글 때문에 멈춘 발행이 위의 신호로 오는가 | 저장소 쪽은 테스트로 확인: 전처리기가 종료 코드 1로 끝나고 볼트와 출력 폴더에 아무것도 쓰지 않습니다(`preprocessor/tests/stops_test.rs`). Jenkins에서 단계가 실패로 끝나는 것과 알림은 실제로 멈춘 발행에서 보지 못했습니다 |

## 남은 일

- **발행이 실패한 그 밤에 알림 받기.** `Jenkinsfile`의 실패 처리(`post { failure { … } }`)에서 `ops/watch/ping-heartbeat.sh fail`을 보내면, 하트비트 서비스가 침묵을 기다리지 않고 바로 알립니다. 지금은 실패한 발행이 신호를 보내지 않아 26시간 뒤에야 알림이 옵니다. 글 때문에 발행이 멈추는 일이 늘 수 있어 더 필요해졌습니다. 2026-12-28부터는 브라우저 검사가 실패한 밤에도 발행이 멈춥니다("발행이 검증 때문에 멈췄을 때"). 야간 발행 경로를 바꾸는 일이라 따로 올리고, 실제 Jenkins에서 한 번 확인합니다.
- **Mac의 디스크 여유 경보.** Alloy에 `prometheus.exporter.unix`의 `filesystem` 수집기만 켜서 `node_filesystem_avail_bytes`를 보내고, 여유가 15% 아래면 알리는 규칙을 둡니다. Mac의 설정을 바꾸는 일이라 따로 진행합니다.
- **Jenkins 프로세스 로그 회전.** `/opt/homebrew/var/log/jenkins/`의 `output.log`, `error.log`는 launchd가 쓰는 파일이라 Jenkins가 돌리지 못합니다. 초기화 전에 `error.log`가 1GB를 넘은 적이 있습니다. `newsyslog` 설정을 두는 안을 따로 진행합니다.

## 비용과 한도 (2026-12-25 확인)

| 서비스 | 쓰는 것 | 무료 한도 | 이 구성의 사용량 |
| --- | --- | --- | --- |
| Grafana Cloud Free | Synthetic Monitoring API 검사 | 월 100,000회 | 월 43,200회 |
| Healthchecks.io Hobbyist | 검사 | 20개 | 2개 |
| GitHub Actions | 공개 저장소의 표준 러너 | 무료 | 하루 4회, 회당 1분 미만 |

세 곳 모두 한도를 넘어도 청구되지 않는 플랜입니다. 유료 플랜으로 올리는 일은 소유자만 합니다.

## 참고 문서

- https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows (schedule)
- https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/control-deployments (`deployment: false`)
- https://grafana.com/docs/grafana-cloud/testing/synthetic-monitoring/configure-alerts/configure-per-check-alerts/
- https://grafana.com/docs/grafana/latest/alerting/fundamentals/alert-rule-evaluation/nodata-and-error-states/ (`DatasourceNoData`, `rulename`)
- https://grafana.com/pricing/
- https://healthchecks.io/docs/http_api/
- https://healthchecks.io/pricing
