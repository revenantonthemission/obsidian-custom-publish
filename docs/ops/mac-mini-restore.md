# Mac mini 복구 절차

Mac을 초기화했거나 계정이 바뀌었을 때 rvnnt.dev 서빙, 매일 자동 발행(Jenkins), 관측(Alloy)을 되살리는 순서입니다. 2026-12-25 복구에서 실제로 밟은 순서를 정리했습니다. 특정 도구나 AI 모델에 기대지 않고, 사람이든 자동화든 위에서부터 따라가면 됩니다.

## 구성

| 서비스 | launchd 이름 | 주소 | 설정 견본 |
|---|---|---|---|
| 블로그 서버 | `dev.rvnnt.blog` | 127.0.0.1:8080 | `ops/mac/launchd/dev.rvnnt.blog.plist` |
| Cloudflare 터널 | `dev.rvnnt.tunnel` | rvnnt.dev → 127.0.0.1:8080 | `ops/mac/launchd/dev.rvnnt.tunnel.plist`, `ops/mac/cloudflared/obsidian-blog.yml` |
| Jenkins | `homebrew.mxcl.jenkins` | 127.0.0.1:8081 | `ops/mac/launchd/homebrew.mxcl.jenkins.plist`, `ops/mac/jenkins/obsidian-blog-develop.xml` |
| Alloy | `sh.brew.alloy` | 127.0.0.1:12345 | `ops/mac/launchd/sh.brew.alloy.plist`, `ops/alloy/config.alloy` + `ops/alloy/checks-jsonl.alloy` |

웹 루트는 `~/Sites/obsidian-blog`입니다. 웹 루트에 빌드 결과만 있으면 1~3단계로 사이트가 다시 열립니다. Jenkins와 Alloy는 그다음에 해도 됩니다.

## 지킬 것

- 토큰, 비밀번호, `cert.pem`, 터널 인증 파일은 저장소, 로그, 대화에 남기지 않습니다. 계정 로그인, 비밀번호와 토큰 입력, macOS 권한 허용은 소유자가 직접 합니다.
- 모든 서비스는 127.0.0.1에만 엽니다. 밖에서 들어오는 길은 터널 하나입니다.
- **`brew services start jenkins`를 쓰지 않습니다.** plist를 8080으로 다시 만들어 블로그 자리를 가로채고, rvnnt.dev가 Jenkins 화면을 보여 주게 됩니다(2026-08-29에 실제로 있었던 일).
- 옛 사본(clone, 백업)에서 push하지 않습니다. 2026-12-25에 이력을 다시 써서, 옛 이력을 올리면 지운 비공개 파일이 되살아납니다. 저장소는 새로 clone합니다.
- 점검만 할 때는 `curl`을 씁니다. `just deploy`는 볼트에 발행일을 써 넣고, `post-deploy-check.mjs`는 확인이 실패하면 `git revert`와 재배포를 시도합니다.

## 1. 도구

```zsh
brew install git gh cloudflared rust just d2 typst openjdk@21
# nvm을 설치한 뒤
nvm install 24.24.0
npm install -g @mermaid-js/mermaid-cli
npx puppeteer browsers install chrome-headless-shell
```

저장소를 clone하고 `cd site && npm ci`를 한 번 실행합니다.

Jenkins에 맡기지 않고 Mac에서 직접 전처리하려면 두 가지가 더 필요합니다.

- `cargo build --release --locked --manifest-path preprocessor/Cargo.toml`
- mermaid 그림을 그릴 브라우저 지정. `.puppeteer-config.json`은 git이 무시하는 파일이라 clone에 없습니다. `PUPPETEER_EXECUTABLE_PATH`에 `~/.cache/puppeteer/chrome-headless-shell/` 아래의 실행 파일 경로를 넣습니다. 없는 브라우저를 가리키면 mermaid 그림이 모두 실패합니다. Jenkins는 이 경로를 스스로 찾습니다.

아래에서 쓸 값을 정해 둡니다.

```zsh
REPO=<clone한 폴더의 절대 경로>
NODE_BIN="$HOME/.nvm/versions/node/v24.24.0/bin"
TUNNEL_ID=<cloudflared tunnel list에 나오는 obsidian-blog의 ID>
render() {
  sed -e "s|__HOME__|$HOME|g" -e "s|__REPO__|$REPO|g" \
      -e "s|__NODE_BIN__|$NODE_BIN|g" -e "s|__TUNNEL_ID__|$TUNNEL_ID|g" "$1"
}
mkdir -p ~/Library/LaunchAgents ~/Library/Logs ~/.cloudflared
```

node 버전을 올리면 블로그와 Jenkins의 plist에 있는 경로도 함께 바꿉니다.

### Node를 올릴 때

`.node-version`을 올리는 변경이 병합된 날에, 그날의 야간 작업 전에 합니다. 야간 작업은 `just verify`를 부르고, Jenkins의 Node가 `.node-version`과 다르면 첫 줄에서 멈춰 그 밤은 발행되지 않습니다. 2026-12-29에 24.14.0에서 24.24.0으로 올리며 한 번 했습니다. 그때는 새 Node를 `nvm install`로 깔고 `mmdc`를 같은 버전으로 따로 깔았습니다(1번의 둘째 방법). 2번은 견본에서 다시 만드는 대신, 설치된 plist 둘의 Node 경로만 백업을 남기고 바꾼 뒤 `plutil -lint`로 확인하고 다시 올렸습니다(`launchctl bootout` 뒤 서비스가 내려간 것을 기다렸다가 `bootstrap`). 두 서비스가 종료 코드 0으로 다시 올라왔고 블로그가 200으로 답했습니다. 아래에 적은 그대로의 순서(전역 패키지를 옮기며 깔기, 견본에서 다시 만들기)는 이 Mac에서 해 보지 않았습니다.

1. 새 Node를 깔면서 전역 패키지를 옮깁니다. `mmdc`는 Node 버전마다 따로 깔리는 전역 패키지입니다. 옮기지 않으면 새 경로에 `mmdc`가 없어 야간 작업이 다이어그램을 그리지 못하고 발행이 멈춥니다.

   ```zsh
   nvm install --reinstall-packages-from=<옛 버전> <새 버전>
   "$HOME/.nvm/versions/node/v<새 버전>/bin/mmdc" --version
   ```

   둘째 줄이 버전을 찍지 않으면 옮겨지지 않은 것입니다. 새 Node를 쓰는 셸에서 `npm install -g @mermaid-js/mermaid-cli@<옛 Node에 깔린 버전>`으로 깝니다. 같은 버전으로 깔아야 그림이 달라지지 않습니다.

2. 위의 `NODE_BIN`을 새 버전의 경로로 정하고, 블로그와 Jenkins의 plist를 다시 만들어 다시 올립니다. plist 파일을 바꾼 뒤에는 내렸다가 올려야 새 내용이 적용됩니다. Jenkins는 돌고 있는 작업이 없을 때 합니다.

   ```zsh
   render "$REPO/ops/mac/launchd/dev.rvnnt.blog.plist" > ~/Library/LaunchAgents/dev.rvnnt.blog.plist
   launchctl bootout gui/$UID/dev.rvnnt.blog
   launchctl bootstrap gui/$UID ~/Library/LaunchAgents/dev.rvnnt.blog.plist
   curl -sI http://127.0.0.1:8080/ | head -1    # 200

   render "$REPO/ops/mac/launchd/homebrew.mxcl.jenkins.plist" > ~/Library/LaunchAgents/homebrew.mxcl.jenkins.plist
   launchctl bootout gui/$UID/homebrew.mxcl.jenkins
   launchctl bootstrap gui/$UID ~/Library/LaunchAgents/homebrew.mxcl.jenkins.plist
   ```

3. 밖에서 사이트가 열리는지 보고(`curl -sI https://rvnnt.dev/ | head -1`), 다음 야간 발행 뒤 `/build.json`의 시각이 바뀌었는지 봅니다.

옛 버전의 Node는 지우지 않아도 됩니다. 되돌릴 때는 `NODE_BIN`을 옛 경로로 정하고 2번을 다시 합니다.

## 2. 블로그 서버

웹 루트에 마지막 빌드가 없으면 백업에서 `~/Sites/obsidian-blog`로 옮깁니다.

```zsh
render "$REPO/ops/mac/launchd/dev.rvnnt.blog.plist" > ~/Library/LaunchAgents/dev.rvnnt.blog.plist
plutil -lint ~/Library/LaunchAgents/dev.rvnnt.blog.plist
launchctl bootstrap gui/$UID ~/Library/LaunchAgents/dev.rvnnt.blog.plist
curl -sI http://127.0.0.1:8080/ | head -1    # 200
```

## 3. 터널

터널과 DNS 기록은 Cloudflare에 남아 있으므로 새로 만들지 않습니다. 이 Mac의 인증 파일만 다시 받습니다.

```zsh
cloudflared tunnel login                     # 브라우저에서 소유자가 승인
cloudflared tunnel list
cloudflared tunnel token --cred-file ~/.cloudflared/$TUNNEL_ID.json obsidian-blog >/dev/null
chmod 700 ~/.cloudflared && chmod 600 ~/.cloudflared/cert.pem && chmod 400 ~/.cloudflared/$TUNNEL_ID.json
render "$REPO/ops/mac/cloudflared/obsidian-blog.yml" > ~/.cloudflared/obsidian-blog.yml
render "$REPO/ops/mac/launchd/dev.rvnnt.tunnel.plist" > ~/Library/LaunchAgents/dev.rvnnt.tunnel.plist
launchctl bootstrap gui/$UID ~/Library/LaunchAgents/dev.rvnnt.tunnel.plist
```

`--cred-file`을 빼면 토큰이 화면에 그대로 나옵니다.

밖에서 `https://rvnnt.dev/`, `/writing/all`, `/resume.pdf`가 200이고 `/tags`가 301인지 봅니다. 530이나 1033이면 터널이 연결되지 않은 것입니다.

## 4. 볼트

iCloud Drive의 Obsidian 볼트에서 `Areas/Notes`만 "지금 다운로드"합니다. 볼트 전체를 받으면 빌드에 필요 없는 `.git`까지 받느라 오래 걸립니다. 다 받기 전에는 빌드하지 않습니다. 빠진 글이 사이트에서 사라질 수 있습니다.

받는 양이 몇 분 동안 그대로면 동기화가 멈춘 것입니다. 이 Mac에서 바뀐 파일이 모두 올라갔는지 확인한 뒤 `bird`와 `fileproviderd`를 일반 종료하면 macOS가 다시 띄웁니다.

## 5. Jenkins

```zsh
brew install jenkins                         # 켜지 않습니다
mkdir -p /opt/homebrew/var/log/jenkins
(umask 077; touch /opt/homebrew/var/log/jenkins/{output,error}.log)
render "$REPO/ops/mac/launchd/homebrew.mxcl.jenkins.plist" > ~/Library/LaunchAgents/homebrew.mxcl.jenkins.plist
grep -c 'httpPort=8081' ~/Library/LaunchAgents/homebrew.mxcl.jenkins.plist    # 1
launchctl bootstrap gui/$UID ~/Library/LaunchAgents/homebrew.mxcl.jenkins.plist
curl -sI http://127.0.0.1:8080/ | head -1    # 여전히 블로그의 200
```

1. 소유자가 `pbcopy < ~/.jenkins/secrets/initialAdminPassword`로 초기 비밀번호를 복사해 `http://127.0.0.1:8081`에 붙여 넣고, 추천 플러그인을 설치하고, 관리자 계정을 만듭니다.
2. 작업을 넣습니다. 견본은 꺼진 상태(`<disabled>true</disabled>`)입니다.

   ```zsh
   mkdir -p ~/.jenkins/jobs/obsidian-blog-develop
   cp "$REPO/ops/mac/jenkins/obsidian-blog-develop.xml" ~/.jenkins/jobs/obsidian-blog-develop/config.xml
   launchctl kickstart -k gui/$UID/homebrew.mxcl.jenkins
   ```

3. 경로는 `Jenkinsfile`이 Jenkins를 실행하는 계정의 홈 폴더를 기준으로 잡습니다. 이 기본값은 2026-12-25에 넣었고 Jenkins에서 아직 돌려 보지 않았습니다(이 Mac에는 아래 전역 변수가 이미 있어 그 값이 먼저 쓰입니다). 확인되기 전까지, 또는 다른 곳을 쓸 때는 Jenkins 관리 → System → Global properties → Environment variables에 `BLOG_WEB_ROOT`, `OBSIDIAN_VAULT_PATH`, `OBSIDIAN_PAGES_PATH`, `PUPPETEER_EXECUTABLE_PATH`를 넣습니다.
4. macOS가 java의 iCloud Drive 접근을 물으면 허용합니다. 전체 디스크 접근 권한은 필요 없습니다.
5. 볼트를 다 받은 뒤 작업을 켭니다. 야간 실행은 매일 5시대에 한 번 돌고 `main`을 배포합니다([promotion.md](promotion.md)). 작업의 이름은 `obsidian-blog-develop` 그대로입니다.

`RUN_DEPLOY`를 꺼도 전처리 단계는 발행일이 없는 글에 날짜를 써 넣습니다. 볼트를 건드리지 않는 시험 실행은 아닙니다.

야간 작업은 볼트를 읽기 전에 `just verify`를 돌립니다(브라우저 검사 포함, [verification.md](verification.md)의 "Mac의 야간 판정"). 그래서 Jenkins의 PATH에 `just`와 `.node-version`과 같은 Node가 있어야 합니다. 위 plist 견본의 PATH가 1번에서 설치한 것을 가리킵니다. 브라우저 검사가 쓰는 브라우저는 작업이 처음 돌 때 스스로 받습니다(`npx playwright install`). 그 실행은 받는 만큼 오래 걸립니다.

`brew upgrade jenkins`나 `openjdk@21` 갱신 뒤에는 plist가 8081인지 다시 봅니다.

## 6. Alloy

```zsh
brew install grafana-alloy                   # 켜지 않습니다
mkdir -p ~/.config/alloy /opt/homebrew/etc/alloy /opt/homebrew/var/lib/alloy/data
chmod 700 ~/.config/alloy
render "$REPO/ops/mac/launchd/sh.brew.alloy.plist" > ~/Library/LaunchAgents/sh.brew.alloy.plist
cat "$REPO/ops/alloy/config.alloy" "$REPO/ops/alloy/checks-jsonl.alloy" > /opt/homebrew/etc/alloy/config.alloy
chmod 600 /opt/homebrew/etc/alloy/config.alloy
```

1. 소유자가 Grafana Cloud의 Access Policies에서 `metrics:write`와 `logs:write` 권한만 있는 토큰을 만들고, 옛 토큰은 지웁니다. 토큰은 화면에 보이지 않게 넣습니다.

   ```zsh
   (umask 077; read -rs "T?토큰: " && printf %s "$T" > ~/.config/alloy/cloud.token)
   ```

2. `/opt/homebrew/etc/alloy/config.alloy`의 `<LOKI_URL>`, `<LOKI_USER>`, `<PROM_URL>`, `<PROM_USER>`를 스택 화면의 값으로 바꿉니다.
3. `alloy fmt -w <설정 파일>`과 `alloy validate <설정 파일>`로 확인하고 `launchctl bootstrap gui/$UID ~/Library/LaunchAgents/sh.brew.alloy.plist`로 켭니다. 설정을 바꾼 뒤에는 `launchctl kickstart -k gui/$UID/sh.brew.alloy`로 다시 시작합니다.
4. Grafana Explore에서 기간을 **Last 1 hour**로 두고 `up`과 `{job="obsidian-blog"}`가 보이는지 확인합니다. 블로그는 방문 기록을 남기지 않아 로그는 Alloy를 켠 순간에 몰려 있고, 기간이 좁으면 비어 보입니다. Alloy가 처음 켜질 때 읽은 옛 줄도 그 시각으로 찍힙니다. 알림 규칙과 Slack 연결은 Grafana 쪽에 남아 있습니다. 자세한 내용은 [observability-setup.md](observability-setup.md)에 있습니다.

Jenkins는 첫 실행 때 초기 관리자 비밀번호를 로그에 적습니다. 견본은 Jenkins 로그를 끝에서부터 읽어 그 줄을 보내지 않습니다. 이 설정을 빼지 않습니다. 로그 파일을 지웠다가 launchd가 새로 만들면 다른 계정도 읽을 수 있는 권한(644)이 되므로 600으로 되돌립니다.

## 7. 마지막 확인

- `just drift`가 모두 `OK`인지 봅니다.
- 네 서비스를 하나씩 `launchctl kickstart -k`로 다시 시작해 스스로 돌아오는지 봅니다.
- `lsof -nP -iTCP -sTCP:LISTEN`에서 8080, 8081, 12345가 127.0.0.1에만 열려 있는지 봅니다.
- 다음 날 5시대 실행이 성공했는지, `~/Library/Logs/obsidian-blog/checks.jsonl`에 새 줄이 생겼는지 봅니다.
- 발행 하트비트의 주소 파일(`~/.config/obsidian-blog/publish-heartbeat.url`)은 Mac과 함께 사라집니다. [monitoring.md](monitoring.md)의 "하트비트 두 개" 5번으로 다시 만듭니다. 없으면 발행은 되지만 26시간 뒤에 경보가 울립니다.
- 밖에서 `node ops/watch/check-published-build.mjs --origin https://rvnnt.dev`가 `fresh`인지 봅니다.

네 서비스는 모두 로그인한 뒤에 뜹니다. FileVault가 켜져 있으면 정전 뒤 자동으로 재시작해도 누군가 로그인하기 전까지 사이트가 열리지 않습니다.
