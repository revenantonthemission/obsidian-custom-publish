# 운영 관측·비용 설정 (F-4, F-5)

> Mac 밖에서 보는 감시(프로브, 하트비트, `/build.json`)와 "데이터 없음 = 경보" 규칙은 [monitoring.md](monitoring.md)에 있습니다.

이 문서는 `261115-personal-website`의 Observability 산출물(`dashboards.md`, `alarms.md`, `cost-analysis.md`)을 실제 서비스에 연결하기 위한 설정안입니다. **계정 생성·API 키 발급·웹훅 등록은 유지관리자 작업**이며, 자격 증명은 저장소에 커밋하지 않습니다.

최신 공식 문서를 기준으로 수정했습니다(2026-11-21 확인):
- Grafana Alloy — `loki.source.file` / `loki.write` / `prometheus.remote_write` / `sys.env`
- Grafana Alerting — Slack contact point
- Grafana Cloud Pricing / Logs pricing — Free tier 한도와 보존 기간
- Grafana Loki — Compactor retention

## F-4. Grafana Cloud + Alloy + Slack

### 1. 자격 증명(저장소 밖)

| 환경 변수 | 용도 |
|---|---|
| `GRAFANA_CLOUD_PROM_URL` | Prometheus remote_write URL (예: `https://prometheus-<region>.grafana.net/api/prom/push`) |
| `GRAFANA_CLOUD_PROM_USER` | Prometheus numeric user ID |
| `GRAFANA_CLOUD_API_KEY` | Grafana Cloud API key (Prometheus·Loki 공용) |
| `GRAFANA_LOKI_URL` | Loki push URL (예: `https://logs-<region>.grafana.net/loki/api/v1/push`) |
| `GRAFANA_LOKI_TENANT` | Loki numeric tenant ID |
| `SLACK_WEBHOOK_URL` | Slack Incoming Webhook URL(`https://hooks.slack.com/services/...`) |

`.env*`는 `.gitignore`로 제외됩니다. Alloy 설정은 환경 변수 이름만 참조하고 값은 저장하지 않습니다.

**주의**: Alloy River에서 환경 변수는 `env("NAME")`이 아니라 **`sys.env("NAME")`** 입니다. Grafana Alloy 문서의 managed-service 예제도 `sys.env(...)`를 사용합니다.

**실제 동작하는 구성(2026-11-21 확인)**: launchd 서비스(`sh.brew.alloy`)는 `.zshrc`의 환경 변수를 상속하지 않아 `sys.env(...)`가 빈 값이 되었습니다. 그래서 설정 파일(`/opt/homebrew/etc/alloy/config.alloy`)의 토큰은 `password_file`로 바꾸고, 권한 600인 토큰 파일 두 개를 사용합니다.
- `~/.config/alloy/fleet.token` — Fleet Management용, scope `set:alloy-data-write`
- `~/.config/alloy/cloud.token` — Loki/Prometheus 전송용, scope `metrics:write` + `logs:write`
- 토큰 스코프가 부족하면 `remotecfg`는 `invalid scope requested`, 전송은 401 `invalid scope requested`, 빈 값이면 `invalid token`이 납니다.
- 설정 변경 후 재시작: `launchctl kickstart -k gui/$(id -u)/sh.brew.alloy`

### 2. Alloy 설정(`/opt/homebrew/etc/alloy/config.alloy`)

> 실제로 쓰는 전체 설정은 `ops/alloy/config.alloy`(본문)와 `ops/alloy/checks-jsonl.alloy`(체크 기록)에 있고, 설치 순서는 [mac-mini-restore.md](mac-mini-restore.md) 6단계에 있습니다. 아래는 구성 요소를 설명하기 위한 예입니다.

```hcl
loki.source.file "blog" {
  targets    = [{ __path__ = sys.env("HOME") + "/Library/Logs/obsidian-blog-*.log" }]
  forward_to = [loki.write.default.receiver]

  file_match {
    enabled     = true
    sync_period = "10s"
  }
}

loki.write "default" {
  endpoint {
    url       = sys.env("GRAFANA_LOKI_URL")
    tenant_id = sys.env("GRAFANA_LOKI_TENANT")

    basic_auth {
      username = sys.env("GRAFANA_LOKI_TENANT")
      password = sys.env("GRAFANA_CLOUD_API_KEY")
    }
  }
}

prometheus.remote_write "default" {
  endpoint {
    url = sys.env("GRAFANA_CLOUD_PROM_URL")

    basic_auth {
      username = sys.env("GRAFANA_CLOUD_PROM_USER")
      password = sys.env("GRAFANA_CLOUD_API_KEY")
    }
  }
}
```

- Alloy 문서는 `local.file_match`보다 `loki.source.file`의 내장 `file_match` 블록을 권장합니다(컴포넌트 간 통신 오버헤드 제거). 이전 초안의 `local.file_match` 방식은 여전히 동작하지만 비권장입니다.
- Jenkins 프로세스 로그(`/opt/homebrew/var/log/jenkins/{output,error}.log`)도 같은 패턴의 `loki.source.file` 블록으로 추가합니다.
- `loki.write` endpoint는 `password`를 직접 받지 않습니다. 인증은 `basic_auth` / `authorization` / `bearer_token` 중 하나여야 합니다. 이전 초안의 `password = env(...)`는 잘못된 설정이었습니다.
- `prometheus.remote_write`도 `basic_auth` 안에 username/password를 둡니다. URL은 실제 스택의 region 값으로 교체해야 합니다.

**체크 기록**: `site/scripts/post-deploy-check.mjs`가 실행될 때마다 H1–H3 결과를 `~/Library/Logs/obsidian-blog/checks.jsonl`에 한 줄씩 덧붙입니다(`timestamp`, `target`, `status`, `note` + `check`, `origin`, `httpStatus`, `attempts`). 경로는 `--checks-log <path>` 또는 `OBSIDIAN_BLOG_CHECKS_LOG`로 바꾸고, `--no-checks-log`로 끕니다. 기록 실패는 검사 결과와 자동 복구에 영향을 주지 않습니다.

같은 시각으로 빌드 경고의 수도 종류마다 한 줄씩 덧붙입니다(2026-12-26부터). 이 줄은 `check`가 경고의 종류, `origin`이 `build`, `status`가 `pass`·`warn`·`fail`이고, `httpStatus`와 `attempts` 대신 `count`를 가집니다. 형식, 종류, 알림 규칙은 [monitoring.md](monitoring.md)의 "발행의 경고"에 있습니다.

`just slo-report`가 이 파일로 S6(가용성 하한과 남은 오류 예산), S3(H1·H2), S4(H3)를 계산합니다(`--days`, `--now`, `--json`, `--log`). 자동 프로브가 없으므로(Q1 B) S6의 장애 시간은 "실패한 확인 횟수 × 확인 간격 중앙값"의 상한입니다. 기록이 30일을 다 채우기 전에는 보고서에 부분 창 경고가 붙습니다.

**체크 기록 전송**: `ops/alloy/checks-jsonl.alloy`를 `/opt/homebrew/etc/alloy/config.alloy`에 덧붙이면 Alloy가 `checks.jsonl`을 읽어 두 곳으로 보냅니다.

| 대상 | 이름 | 레이블 | 값 |
|---|---|---|---|
| Loki | `{job="obsidian-blog-checks"}` | `check`, `origin`, `status`, `filename` | 원문 JSON 한 줄, 로그 시각 = 체크 시각 |
| Prometheus | `post_deploy_check_result` | `check`(H1–H3, 빌드 경고의 종류), `origin`(local·public·build), `job`, `filename` | 1 = pass, 0 = 그 밖(fail, warn) |

- 조각은 같은 설정 안의 `loki.write "default"`를 참조합니다. 이름이 다르면 맞춰 바꿉니다.
- 게이지는 Alloy 자체 `/metrics`에 노출됩니다. `up`이 Grafana에 보이는 지금 구성(자체 지표 스크레이프 → `prometheus.remote_write`)이면 따로 추가할 것이 없습니다.
- 체크는 하루 한 번이라 게이지 `max_idle_duration`을 49시간으로 둡니다. 이틀 연속 체크가 없으면 시계열이 사라지고, 아래 규칙은 No data(OK)가 됩니다.
- Alloy를 재시작하면 게이지 값은 메모리에서 사라지고, 파일은 저장된 위치부터 이어 읽습니다. 다음 체크 전까지 `post_deploy_check_result`가 비어 보이는 것은 정상입니다. 이 구간은 Loki 쿼리로 확인합니다.
- 적용: 조각 추가 → `alloy fmt`로 문법 확인 → `launchctl kickstart -k gui/$(id -u)/sh.brew.alloy` → Grafana Explore에서 `{job="obsidian-blog-checks"}`가 보이는지 확인.

### 3. Slack contact point와 알림 규칙 (최신 UI)

Grafana 공식 절차(`Configure Slack for Alerting`, `Configure Grafana-managed alert rules`) 기준입니다. 예전 문서의 "Configure labels and notifications → Select contact point"는 현재 UI에 없습니다.

**Contact point 만들기**

1. Slack 앱에서 Incoming Webhook을 만들고 `https://hooks.slack.com/services/...` URL을 복사합니다.
2. Grafana → **Alerts & IRM → Alerting → Notification configuration → Contact points**.
3. **Choose Alertmanager** 드롭다운에서 Alertmanager 선택(기본: Grafana Alertmanager).
4. **+ New contact point** → 이름 입력 → **Integration: Slack** → Webhook 필드에 URL 입력 → **Test** → **Save**.

**알림 규칙에서 contact point 연결 (Grafana-managed rule)**

1. Alerts & IRM → Alert rules → **+ New alert rule** → 이름 입력.
2. **Define query and condition** — 데이터 소스·쿼리·조건 입력(Default 또는 Advanced).
3. **Set folder and labels** — 폴더 선택, 라벨은 이 별도 섹션에서 추가(선택).
4. **Configure alert evaluation behavior** — evaluation group과 pending period 지정.
5. **Configure notifications** ← 여기서 contact point 지정:
   - **Default**: contact point를 직접 선택. notification policy를 쓰지 않고 이 규칙의 알림이 모두 그 contact point로 감(단순한 구성에 적합).
   - **Advanced**: notification policy 트리로 라벨 기반 라우팅. `Preview routing`으로 확인 가능.
6. **Configure notification message** — summary, description, Runbook URL(선택).
7. **Save rule**.

규칙마다 지정하지 않으려면 **Notification configuration → Notification policies → Default policy → Default contact point**를 Slack contact point로 바꾸면 모든 알림이 그쪽으로 갑니다.

주의 사항:
- Webhook 방식은 **contact point당 Slack 채널 하나**만 지원합니다.
- Grafana Cloud에서 webhook URL은 **protected field**라 관리자 권한이 있어야 변경할 수 있습니다(RBAC `alert.notifications.receivers.protected:write`).
- 웹훅 URL은 Grafana에 평문 저장되므로 저장소·로그·대시보드에 복사하지 않습니다.

### 4. 등록 순서

1. Grafana Cloud 계정 생성 → API 키/username/tenant ID 확인.
2. Slack Incoming Webhook 생성 → `SLACK_WEBHOOK_URL`.
3. Alloy 설치 후 위 설정 배치, launchd 등록, 로그·지표 전송 확인.
4. 대시보드 import(`dashboards.md` §3), 알림 규칙 등록(아래 표), 테스트 알림 1회. **Query A가 비어 있으면 `DatasourceError`가 발화**하므로 아래 쿼리를 그대로 넣고 No data는 OK(Normal)로 둡니다. **`up` 규칙만 Alerting으로 둡니다**(표 아래 설명).

**H1–H3 알림 규칙(체크 기록 전송 적용 후)**

| 규칙 | 데이터 소스 | Query A | 조건 | 심각도 |
|---|---|---|---|---|
| A1 `/`·글 도달성 실패 | Prometheus | `min by (check, origin) (post_deploy_check_result{check=~"H1|H2"})` | `WHEN last() OF A IS BELOW 1` | P1 |
| A2 구주소 리디렉션 실패 | Prometheus | `min by (origin) (post_deploy_check_result{check="H3"})` | `WHEN last() OF A IS BELOW 1` | P2 |
| A3 공개 경로 실패(로그 기준, Alloy 재시작에도 유지) | Loki | `sum by (check) (count_over_time({job="obsidian-blog-checks", origin="public", status="fail"} [26h]))` | `WHEN last() OF A IS ABOVE 0` | P2 |
| A7 S6 30일 준수율 | Loki | `sum(count_over_time({job="obsidian-blog-checks", check="H1", status="fail"} [30d])) / sum(count_over_time({job="obsidian-blog-checks", check="H1"} [30d]))` | `WHEN last() OF A IS ABOVE 0.001` | P2 |
| Alloy 자체 감시 | Prometheus | `up` | `WHEN last() OF A IS BELOW 1` | P2 |

- `up`은 Mac의 Alloy가 직접 보내는 값이라, Mac이나 Alloy가 꺼지면 0이 되지 않고 사라집니다. 이 규칙의 **Configure no data and error handling → Alert state if no data or all values are null**을 **Alerting**으로 두어야 Mac이 꺼졌을 때 알림이 옵니다. 다른 규칙은 Alloy를 다시 시작하면 다음 배포까지 값이 비므로 Normal이 맞습니다.
- A7은 확인 횟수 기준 실패 비율입니다. 시간 기준 상한(오류 예산 소진율)은 `just slo-report`가 계산합니다.
- 위 규칙은 모두 `check`가 H1–H3이거나 `origin`이 `public`인 줄만 고릅니다. 빌드 경고의 줄(`origin="build"`)은 걸리지 않습니다. 그 줄로 알림을 받는 규칙은 [monitoring.md](monitoring.md)의 "소유자가 설정할 것" 5번에 있습니다.
- Jenkins 빌드 실패(A4)는 빌드 #43–#45처럼 Install 단계에서 끝나면 post-deploy-check가 돌지 않아 위 규칙으로 잡히지 않습니다. A4는 Jenkins 로그 기반 규칙으로 따로 둡니다.
5. 플랜·보존 기간 결정(아래 F-5) 후 첫 청구월에 비용 기준선 기록.

## F-5. 비용 추적과 보존 기간

### 1. 최신 Free tier 한도(Grafana Cloud Pricing 기준)

| 항목 | Free | Pro |
|---|---|---|
| 비용 | $0 | $19/월 + 사용량 |
| Metrics active series | 10,000/월 | 10,000 포함 후 종량 |
| Logs 수집 | 50 GB/월 | 50 GB 포함 후 종량 |
| **보존 기간** | **14일** | metrics 13개월, logs 30일 |
| 지원 | Community | 8×5 email |

**결정(2026-11-21)**: **Free 플랜 유지**. Grafana Cloud 보존 기간은 **14일**을 그대로 수용하고, Pro($19/월)로 올리지 않습니다. 이전 설계(`Q3 B`)의 30일 보존은 클라우드 쪽에서 포기하고, **로컬 로그 파일만 월 1회 정리로 30일**을 맞춥니다. 대시보드의 보존 기간 표기도 14일 기준으로 둡니다.

Grafana Loki 자체 호스팅이라면 `limits_config.retention_period: 720h`(30일)와 `compactor.retention_enabled: true`가 필요하고, 인덱스 period는 24h여야 합니다. Grafana Cloud tenant는 self-serve API/Support로 보존 기간을 조정합니다(로컬 Loki 설정 파일이 아님).

### 2. 비용 장부

인프라 비용은 0원입니다(자체 Mac + 무료 터널). 추적 대상은 Grafana Cloud와 Slack 플랜뿐입니다.

| 항목 | 기준선 | 기록 위치 |
|---|---|---|
| Grafana Cloud | Free $0 (Pro 전환 안 함) | 아래 장부 |
| Slack | 무료 플랜 | 아래 장부 |
| 도메인 `rvnnt.dev` | 기존 소유, 변경 없음 | 아래 장부 |

월 1일에 실제 청구액을 한 줄 추가합니다. 절감액은 추정하지 않고, Free 한도(10k series / 50 GB logs) 도달 여부만 확인합니다(`cost-analysis.md` §4).

```json
{
  "entries": []
}
```

자동 비용 수집 API는 연결하지 않습니다. 외부 서비스 계정과 자격 증명이 준비된 뒤 결정합니다.

## 참고 문서

- https://grafana.com/docs/alloy/latest/reference/components/loki/loki.source.file/
- https://grafana.com/docs/alloy/latest/reference/components/loki/loki.write/
- https://grafana.com/docs/grafana-cloud/send-data/alloy/reference/components/prometheus/prometheus.remote_write/
- https://grafana.com/docs/grafana/latest/alerting/configure-notifications/manage-contact-points/integrations/configure-slack/
- https://grafana.com/docs/grafana/latest/alerting/alerting-rules/create-grafana-managed-rule/
- https://grafana.com/docs/grafana/latest/alerting/configure-notifications/manage-contact-points/
- https://grafana.com/pricing/
- https://grafana.com/docs/grafana-cloud/platform/pricing-and-usage/logs/
- https://grafana.com/docs/loki/latest/operations/storage/retention/
