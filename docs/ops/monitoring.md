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
| 감시자 | `ops/watch/check-published-build.mjs` | GitHub Actions, 6시간마다 | 사이트는 열리지만 빌드가 오래됨, `/build.json`이 없음, 다른 브랜치의 빌드가 올라감 | 최대 6시간 뒤 실행에서 | 감시자 하트비트로 전달 |
| 감시자 하트비트 | 감시자가 실행마다 보내는 신호 | 하트비트 서비스 | 감시자가 실패를 보고함, 또는 감시자 자체가 멈춤 | 실패는 즉시, 침묵은 9시간 | 하트비트 서비스의 알림 |

세 서비스(Grafana Cloud, 하트비트 서비스, GitHub)가 서로 다른 곳에서 돕니다. 하나가 멈춰도 나머지가 남고, 어느 것도 Mac 위에 있지 않습니다.

계획에서 고른 하트비트 서비스는 Healthchecks.io입니다. 스크립트는 주소 하나만 받으므로 같은 방식(`주소`로 성공, `주소/fail`로 실패)을 쓰는 다른 서비스로 바꿀 수 있습니다.

### 상태 (2026-12-25)

| 항목 | 상태 |
| --- | --- |
| `/build.json`을 쓰는 스크립트와 발행 경로의 호출 | 저장소에 있음. 병합 뒤 첫 야간 발행에서 확인 |
| 감시자 스크립트와 예약 워크플로 | 저장소에 있음. 예약 실행은 이 파일이 `main`에 올라간 뒤부터 |
| 프로브, 하트비트 두 개, 알림 규칙 변경 | 소유자가 계정에서 설정. 아래 "소유자가 설정할 것" |
| 경보 훈련 | 설정이 끝난 뒤 한 번. 아래 "경보 훈련" |
| Mac의 디스크 여유 경보, Jenkins 프로세스 로그 회전 | 열려 있음. 아래 "남은 일" |

## `/build.json`

발행된 사이트가 어떤 커밋으로 언제 만들어졌는지를 적은 공개 파일입니다.

```json
{
  "schema": 1,
  "commit": "0123456789abcdef0123456789abcdef01234567",
  "ref": "develop",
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
- 정각을 피한 것은 GitHub가 정각에 몰린 예약 실행을 늦추거나 빠뜨리기 때문입니다. 그래도 수십 분 늦을 수 있어, 감시자 하트비트의 유예를 3시간으로 둡니다.
- 공개 저장소에서 60일 동안 활동이 없으면 GitHub가 예약 워크플로를 끕니다. 이때는 감시자 하트비트가 침묵을 알립니다. Actions 화면의 watch 워크플로에서 **Enable workflow**를 누르면 다시 돕니다.
- 감시자 파일을 고치는 PR에서는 한 번 돌려 보고 결과만 적습니다(`dry-run` 작업). 판정하지 않고, 비밀도 쓰지 않습니다.
- 운영 빌드 대상을 `main`으로 바꾼 뒤에는 워크플로의 `WATCH_EXPECT_REF`를 `main`으로 고칩니다. 그때부터 `develop`의 빌드가 운영에 올라가면 감시자가 실패합니다.

## 하트비트

`ops/watch/ping-heartbeat.sh ok` 또는 `fail`이 하트비트 주소로 신호를 보냅니다. 주소를 아는 사람은 경보를 잠재울 수 있으므로 주소는 비밀입니다. 인자로 받지 않고, 출력하지 않고, 저장소에 두지 않습니다.

| 하트비트 | 보내는 쪽 | 주소가 있는 곳 | 기대 주기 / 유예 |
| --- | --- | --- | --- |
| 발행 | `Jenkinsfile` Deploy 단계의 마지막 줄. 배포 후 점검이 통과한 뒤에만 | Mac의 `~/.config/obsidian-blog/publish-heartbeat.url` (권한 600, 첫 줄) | 1일 / 2시간 |
| 감시자 | `watch.yml`의 마지막 단계 | GitHub 환경 `watch`의 비밀 `WATCH_HEARTBEAT_URL` | 6시간 / 3시간 |

- 주소가 없으면 스크립트는 "not configured, skipped"라고 쓰고 0으로 끝납니다. 그래서 설정 전에도 발행과 감시자가 그대로 돕니다.
- 하트비트 서비스에 닿지 못해도 0으로 끝납니다. 감시가 발행을 막지 않게 하기 위해서입니다.
- https가 아닌 주소는 보내지 않습니다.
- 자동 복구가 돌았거나 점검이 실패한 발행은 신호를 보내지 않습니다. 26시간 뒤에 경보가 울리는 것이 맞습니다.

비밀의 목록(이름, 권한, 만료일, 쓰는 곳)은 값 없이 비공개 저장소에 둡니다. 이 저장소에는 위 표의 "어디에 있는지"까지만 적습니다.

## 소유자가 설정할 것

계정 로그인과 주소 발급이 필요해 소유자가 직접 합니다. 순서대로 하면 됩니다. 화면 이름은 2026-12 기준이며 달라졌으면 가까운 이름을 고릅니다.

### 1. 하트비트 두 개 (Healthchecks.io)

1. 계정을 만들고 2단계 인증을 켭니다. 무료 플랜은 검사 20개까지입니다.
2. 검사 `publish`: Period 1 day, Grace Time 2 hours.
3. 검사 `watch`: Period 6 hours, Grace Time 3 hours.
4. 알림 받을 곳을 확인합니다. 기본은 계정 메일입니다. Slack으로도 받으려면 Integrations에서 Slack을 더합니다.
5. `publish`의 핑 주소를 복사한 뒤 Mac에서:

   ```zsh
   mkdir -p ~/.config/obsidian-blog && chmod 700 ~/.config/obsidian-blog
   (umask 077; pbpaste > ~/.config/obsidian-blog/publish-heartbeat.url)
   pbcopy < /dev/null
   HEARTBEAT_URL_FILE=~/.config/obsidian-blog/publish-heartbeat.url bash ops/watch/ping-heartbeat.sh ok
   ```

   `heartbeat: sent (ok)`가 나오고 Healthchecks의 `publish`가 초록으로 바뀌면 됩니다. 주소를 터미널에 직접 치지 않는 것은 셸 기록에 남기지 않기 위해서입니다.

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
5. 알림이 기존 Slack 연락처로 가는지 검사의 **Notify** 줄에서 확인합니다.

무료 플랜의 한도는 한 달 API 검사 100,000회입니다. 위 설정은 2곳 × (43,200분 ÷ 2분) = 43,200회를 씁니다. HTTP 검사는 페이지의 스크립트를 실행하지 않으므로 방문 집계에 잡히지 않습니다.

### 4. 알림 규칙: 데이터 없음을 경보로

[observability-setup.md](observability-setup.md)의 규칙 표에 아래를 더하거나 고칩니다.

| 규칙 | 데이터 소스 | 쿼리 | 조건 | 데이터 없음 |
| --- | --- | --- | --- | --- |
| Alloy 자체 감시 (있던 규칙) | Prometheus | `up` | `IS BELOW 1` | **Alerting**으로 되어 있는지 확인 |
| 발행 확인 기록 없음 (새 규칙) | Loki | `sum(count_over_time({job="obsidian-blog-checks"} [26h]))` | `IS BELOW 1` | **Alerting** |

두 번째 규칙은 값이 있으면 언제나 정상이고, 26시간 동안 점검 기록이 한 줄도 없을 때만 "데이터 없음"으로 울립니다. 발행 하트비트와 같은 것을 다른 서비스에서 한 번 더 보는 규칙입니다. A1, A2는 Alloy를 다시 시작하면 다음 발행까지 값이 비므로 지금처럼 Normal로 둡니다.

## 경보 훈련

설정이 끝나면 한 번 하고, 구성이 바뀌면 다시 합니다. 결과는 `docs/ops/drills/YYYY-MM-DD.md`에 아래 양식으로 남깁니다. 주소와 계정 이름은 적지 않습니다.

| # | 상황 | 만드는 법 | 통과 기준 | 되돌리는 법 |
| --- | --- | --- | --- | --- |
| 1 | 서버 중단 | `launchctl bootout gui/$UID/dev.rvnnt.blog` | 10분 안에 Slack 알림 | `launchctl bootstrap gui/$UID ~/Library/LaunchAgents/dev.rvnnt.blog.plist` |
| 2 | 발행 실패 신호 | `HEARTBEAT_URL_FILE=~/.config/obsidian-blog/publish-heartbeat.url bash ops/watch/ping-heartbeat.sh fail` | 몇 분 안에 하트비트 알림 | 같은 명령을 `ok`로 |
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
| Jenkins에서 `/build.json`이 쓰이는가 | 병합 뒤 첫 야간 발행에서 확인. Jenkins가 브랜치 이름을 넘기지 않으면 `ref`가 `null`로 나옵니다. |
| 환경의 브랜치 제한이 `deployment: false`에서도 지켜지는가 | 미확인. 환경을 만든 뒤 `main`이 아닌 브랜치에서 watch를 실행해 거부되는지 한 번 봅니다. |
| 프로브, 하트비트, 알림 규칙 | 소유자 설정 뒤 경보 훈련에서 확인 |

## 남은 일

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
- https://grafana.com/pricing/
- https://healthchecks.io/docs/http_api/
- https://healthchecks.io/pricing
