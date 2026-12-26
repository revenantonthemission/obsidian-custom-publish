# 옵시디언 문법 계약

글은 Obsidian에서 씁니다. 편집기를 새로 만들지 않는 한, 사이트는 Obsidian의 문법을 모두 받아 Obsidian이 보여 주는 대로 보여 줘야 합니다(소유자의 기준, 2026-12-25).

이 문서는 그 기준을 검사할 수 있는 말로 옮긴 것입니다. "모든 문법"이 무엇인지 표로 적고, 표의 줄마다 시험 글과 판정을 붙였습니다. 어떤 문법이 되고 어떤 문법이 아직 안 되는지는 이 문서의 표가 답이고, 표가 맞는지는 `just verify-fast`가 답합니다.

## 구성

| 무엇 | 어디 | 하는 일 |
| --- | --- | --- |
| 표 | [site/scripts/syntax/contract.mjs](../../site/scripts/syntax/contract.mjs) | 문법 한 가지가 한 줄입니다. Obsidian에서 어떻게 보이는지를 발행 결과에 대한 검사로 적습니다 |
| 시험 글 | [fixtures/vault/Syntax/](../../fixtures/vault/Syntax) | 줄마다 노트 하나(`<번호>.md`), 그 노트가 가리키는 노트와 첨부 파일 |
| 판정 | [site/tests/unit/syntax-contract.test.ts](../../site/tests/unit/syntax-contract.test.ts) | 시험 글을 실제 전처리기로 발행하고, 사이트의 렌더러(`renderMarkdown`)로 그린 뒤, 줄마다 검사합니다 |
| 두 해석기 대조 | [site/tests/unit/hidden-text-readers.test.ts](../../site/tests/unit/hidden-text-readers.test.ts) | 무작위로 만든 노트에서, 전처리기가 코드로 보고 남긴 주석 표시를 사이트의 렌더러도 코드로 그리는지 봅니다(아래 "숨긴 글") |
| 수식 대조 | [site/tests/unit/math-readers.test.ts](../../site/tests/unit/math-readers.test.ts) | 무작위로 만든 노트에서, 전처리기가 수식으로 읽은 것을 사이트의 렌더러가 같은 수식으로 그리는지 봅니다(아래 "수식") |
| 이 문서 | `docs/authoring/obsidian-syntax.md` | 아래 "문법 표"는 위의 표에서 만들어집니다. 둘이 다르면 판정이 실패합니다 |

판정과 대조는 사이트의 단위 테스트(`npm run test:unit`)에 들어 있습니다. 그래서 `just verify-fast`, GitHub Actions의 판정, 야간 발행의 검증 단계가 모두 돌립니다. 새 명령이나 새 패키지는 없습니다.

## 줄의 상태

- **같음**: 그 줄의 검사를 모두 통과해야 합니다. 실패하면 되던 것이 깨진 것입니다.
- **아직 다름**: 검사 가운데 하나 이상이 여전히 실패해야 합니다. 모두 통과하면 판정이 실패하면서 그 줄을 "같음"으로 옮기라고 알려 줍니다.

두 번째 규칙 때문에 "아직 다른 것"의 목록은 줄어들 수만 있고, 모르는 사이에 바뀌지 않습니다. 무언가를 고쳤는데 표를 안 고친 PR도, 무언가를 깨뜨린 PR도 판정에서 걸립니다.

"같음"을 "아직 다름"으로 되돌리거나, 줄을 지우거나, 검사를 느슨하게 고치는 것은 검사를 약하게 하는 변경입니다. PR 제목에 드러내고 따로 승인받습니다([AGENTS.md](../../AGENTS.md)의 "테스트").

## 줄의 구분

검사는 사이트가 지금 하는 일이 아니라 Obsidian이 하는 일을 적습니다. 다만 줄마다 그 기대가 얼마나 굳은 것인지가 달라서, 구분을 적어 둡니다.

| 구분 | 뜻 | "아직 다름"일 때 할 일 |
| --- | --- | --- |
| 옵시디언 공식 문법 | Obsidian 도움말에 있는 문법 | 고칩니다 |
| 옵시디언 설정에 따라 달라지는 것 | Obsidian의 설정값에 따라 결과가 달라집니다. 검사는 기본값을 따릅니다 | 소유자가 쓰는 설정값을 확인한 뒤 고칩니다 |
| 공개 사이트의 처리를 정해야 하는 것 | 앱 안에서만 뜻이 있거나(`obsidian://`), 공개 사이트에서는 따로 규칙이 필요한 것(원시 HTML, 다른 사이트 임베드, 움직이는 기능). 검사는 제안이고, 소유자가 정하면 그에 맞춰 고칩니다 | 소유자가 정한 뒤 고칩니다 |
| 사이트가 더한 것 | Obsidian은 글자 그대로 보여 주는데 사이트가 일부러 더 풀어 주는 것 | 둘지 뺄지 소유자가 정합니다 |
| 커뮤니티 플러그인 문법 | Obsidian 본체의 문법이 아닙니다. 대응하지 않되, 글에 나오면 빌드가 그 글을 알려 주는 것을 제안합니다 | 알림을 만듭니다 |

도움말이 기대 동작을 적어 두지 않은 줄도 있습니다. 그런 줄에는 표에서 "(도움말 밖)"이 붙고, 무엇에 기댔는지가 문법 표의 "도움말에 없는 기대"에 모여 있습니다(`contract.mjs`의 `restsOn`). Obsidian 앱에서 확인할 때 가장 먼저 볼 줄입니다. 지금은 수식 줄과 그 뒤에 쓴 줄에만 붙였습니다. 그 전에 쓴 줄은 아직 이렇게 가르지 않았습니다.

## 숨긴 글

가장 무거운 약속은 "Obsidian에서 숨긴 글은 어디에도 실리지 않는다"입니다. 다른 줄이 깨지면 모양이 틀어지지만, 이 줄이 깨지면 공개하지 않으려던 글이 공개됩니다.

`%% %%` 주석과 `<!-- -->` 주석은 전처리기가 노트를 읽는 자리에서 지웁니다([preprocessor/src/comments.rs](../../preprocessor/src/comments.rs)). 본문, 다른 글의 임베드, 검색 색인, 미리보기, 백링크, 그래프가 모두 지운 뒤의 글에서 만들어지므로 어느 쪽으로도 나가지 않습니다.

### 규칙

Obsidian 도움말([Basic formatting syntax](https://obsidian.md/help/syntax)의 "Comments")이 정한 것은 넷입니다.

- 줄 안의 주석은 두 `%%`를 한 줄에 둡니다.
- 블록 주석은 `%%`로 시작하는 줄에서 열리고 다음 `%%`에서 끝납니다.
- 블록 주석을 닫지 않으면 읽기 보기는 노트의 나머지를 숨깁니다.
- `%%`를 글자로 보이려면 코드로 적거나 표시마다 백슬래시를 붙입니다.

도움말이 정하지 않은 꼴에서는 편집 보기와 읽기 보기가 주석을 다른 곳에서 끝낸다는 사용자 보고가 있습니다([줄 중간에서 연 `%%`](https://forum.obsidian.md/t/editor-a-opened-mid-line-runs-on-as-a-comment-across-lines-against-the-documented-comment-rules/119752), [여러 줄 주석 안의 `%%`](https://forum.obsidian.md/t/comments-inside-multiline-comments-break/96246)). 글쓴이가 어느 보기를 보며 썼는지는 알 수 없습니다. 그래서 두 가지를 규칙으로 삼았습니다.

1. **두 보기 가운데 한쪽이라도 숨기는 글은 숨깁니다.**
2. **주석이 어디서 끝나는지, 표시가 코드 안인지를 한 가지로 말할 수 없으면 그 자리부터 노트 끝까지 숨기고 경고합니다.** 잘린 글은 눈에 띄어 고치게 되지만, 한번 공개된 주석은 되돌릴 수 없습니다.

주석 표시가 글자로 남는 곳은 셋입니다.

- 펜스(` ``` `, `~~~`)로 감싼 코드 블록의 줄. 인용과 목록 안의 코드 블록도 같습니다.
- 한 줄 안에서 열고 닫은 인라인 코드.
- 백슬래시를 붙인 `\%%`.

그 밖의 자리에서는 이렇게 읽습니다.

| 표시 | 숨기는 범위 |
| --- | --- |
| `<!--` | 다음 `-->`까지 |
| 같은 줄 뒤쪽에 `%%`가 또 있는 `%%` | 그 둘 사이 |
| 줄 처음의 `%%` (앞의 공백과 탭은 빼고 봅니다) | 다음 `%%`까지. 줄을 넘어갑니다 |
| 인용 표시나 목록 표시 바로 뒤의 `%%` | 다음 `%%`까지. 그 `%%`가 줄 처음에 있거나 같은 줄에 `%%`가 또 있으면 노트 끝까지 |
| 다른 글 뒤의 `%%` | 다음 `%%`도 글 뒤에 있고 그 줄에 하나뿐이면 거기까지. 아니면 노트 끝까지 |

줄 안의 주석을 지우면 그 줄의 나머지는 제자리에 남습니다. 여러 줄에 걸친 주석을 지우면 첫 줄과 끝 줄에 남은 글이 한 줄로 이어지고, 공백만 남은 줄은 없어집니다.

### 노트 끝까지 숨기는 꼴과 경고

아래 꼴에서는 그 자리부터 노트 끝까지 숨깁니다. 발행은 계속되고 종료 코드도 그대로입니다. 표준 오류에 노트마다 한 줄이 나옵니다.

```text
warning: <노트 경로>:<줄>: hid the rest of the note: <이유>
```

줄 번호는 파일에서의 줄입니다. 발행 날짜를 써 넣는 실행에서는 써 넣은 뒤의 줄 번호입니다.

| 꼴 | 시험 글 |
| --- | --- |
| 줄 처음에서 연 `%%`를 닫지 않음. Obsidian의 읽기 보기도 끝까지 숨깁니다 | l06 |
| `<!--`를 닫지 않음 | l14 |
| 줄 중간에서 연 `%%`를 닫지 않음. 편집 보기는 끝까지 주석으로 보고, 읽기 보기는 글자로 볼 수 있습니다 | l19 |
| 줄 중간에서 연 주석을 닫을 `%%`가 줄 처음에 있거나, 같은 줄에 `%%`가 또 있음. 읽기 보기는 그 `%%`를 새 주석의 시작으로 읽을 수 있습니다 | l20 |
| 주석 안에서 연 백틱이나 코드 펜스가 다음 `%%`에서도 열려 있음 | l21 |
| 닫을 `%%`에 백슬래시가 붙음 | l22 |
| 여러 줄에 걸친 인라인 코드 안의 주석 표시 | l23 |
| `$` 때문에 코드인지 수식인지 갈리는 자리의 주석 표시 | l24 |
| 주석을 지우면 양쪽의 글자가 붙어 새 주석 표시가 됨 (`%<!-- -->%`) | l25 |
| 그 줄만 따로 읽거나 표의 줄로 읽으면 코드가 아닌 인라인 코드 안의 주석 표시 | l28 |

이 밖에, 주석과 코드가 서로의 읽기를 계속 바꿔 판정이 끝나지 않는 노트는 첫 주석부터 숨깁니다. 시험 글은 없고 `comments.rs`의 단위 테스트가 봅니다.

경고를 받으면 그 줄의 주석을 한 줄 안에서 닫거나, 줄 처음의 `%%`로 열고 닫는 블록 주석으로 바꿉니다. 코드에 `%%`를 적으려던 것이면 펜스 코드 블록에 넣거나 한 줄짜리 인라인 코드로 적습니다.

### 해석기가 갈리는 곳

"코드 안의 표시는 글자"라는 규칙을 쓰려면 어디가 코드인지를 정해야 합니다. 전처리기는 CommonMark 해석기(`pulldown-cmark`)로 정하고([preprocessor/src/code.rs](../../preprocessor/src/code.rs)), 남은 글은 사이트의 렌더러가 다시 읽습니다. 둘이 다르게 읽으면 전처리기가 코드로 보고 남긴 주석이 페이지에 글자로 나옵니다. 그래서 둘이 갈릴 수 있는 곳에서는 코드라고 믿지 않습니다.

| 갈리는 곳 | 하는 일 | 시험 글 |
| --- | --- | --- |
| `$`와 백틱이 겹친 곳. `$`를 수식으로 읽는 규칙이 해석기마다 다릅니다 | 세 가지로 읽어 모두 코드로 보는 곳만 믿습니다. 엄격한 읽기, `$` 둘을 보이는 대로 짝짓는 느슨한 읽기, 발행에 쓰는 읽기(아래 "수식")입니다. 사이트는 이제 `$$…$$`만 수식으로 읽으므로 느슨한 읽기는 사이트의 읽기가 아닙니다. 더 숨기는 쪽의 여유로 남겨 두었습니다 | l24 |
| 닫는 펜스 뒤의 탭. 전처리기의 해석기는 공백만 받습니다 | 해석기에 주기 전에 그 탭을 같은 수의 공백으로 바꿉니다 | l27 |
| 문단 중간에서 시작하는 표. 사이트는 아래에 구분 줄(`\| - \| - \|`)이 오면 그 윗줄을 표의 머리줄로 읽고 `\|`에서 칸을 나눕니다 | 주석 표시를 품은 인라인 코드는 그 줄만 따로 읽어도, 표의 칸 하나만 읽어도 같은 코드일 때만 믿습니다 | l28 |
| 여러 줄에 걸친 인라인 코드. 문단이 어디서 끝나는지가 해석기마다 다릅니다 | 믿지 않습니다 | l23 |

### Obsidian보다 더 숨기는 곳

Obsidian이 어떻게 읽는지 확인하지 못했거나 사이트가 다르게 읽을 수 있는 곳에서는 더 숨기는 쪽을 골랐습니다.

- 빈칸 네 개 들여쓰기로만 만든 코드 블록, 수식, 원시 HTML 블록 안의 `%%`와 `<!--`는 주석으로 읽습니다. 코드에 이 글자를 적을 때는 ` ``` `나 `~~~`로 감쌉니다. 수식 안의 TeX 주석(`%` 하나)은 숨긴 글로 보지 않습니다.
- 여는 펜스 뒤에 적은 낱말(언어 이름 자리)에 든 표시도 주석으로 읽습니다(l26). 위키링크의 표시 이름과 그림 설명 안의 코드에 든 표시도 같습니다.
- 줄 중간에서 연 `<!--`를 닫지 않으면 노트 끝까지 숨깁니다. 브라우저는 이때 `<!--`를 글자로 보여 줍니다. `<!--`는 백슬래시를 붙여도 주석입니다.
- 들여쓴 `%%`도 줄 처음의 `%%`로 칩니다.

### 지키는 장치

- **문법 표의 줄.** 숨긴 글을 다루는 줄(`contract.mjs`에 `hides: true`)의 시험 글은 숨긴 부분마다 그 줄만의 표식 단어를 넣어 두었습니다. 판정은 본문만이 아니라 전처리기가 쓴 **모든 파일**에서 그 단어를 찾습니다. 경고가 나와야 하는 줄은 경고문과 줄 번호도 봅니다(`warns`).
- **Rust 테스트.** [preprocessor/tests/hidden_text_test.rs](../../preprocessor/tests/hidden_text_test.rs)가 임시 볼트를 발행해 같은 것을 한 번 더 봅니다. 주석 안의 링크가 백링크와 그래프에 잡히지 않는지, 경고의 줄 번호가 맞는지도 여기서 봅니다. `comments.rs`의 속성 테스트는 무작위 노트에서 "지운 글을 다시 지워도 그대로다"를 지킵니다.
- **두 해석기 대조.** [site/tests/unit/hidden-text-readers.test.ts](../../site/tests/unit/hidden-text-readers.test.ts)가 문법 조각을 무작위로 이어 붙인 노트 1,500개를 실제 전처리기로 발행하고 사이트의 렌더러로 그립니다. 주석 표시가 코드 밖에 남거나 HTML 주석이 페이지에 남으면 실패합니다. 씨앗이 고정돼 있어 매번 같은 노트를 봅니다.

`comments.rs`, `code.rs`, `site/src/lib/render.ts`를 고치거나 두 해석기 가운데 하나의 버전을 올릴 때는 대조를 넓혀 돌립니다. 씨앗을 바꾸면 다른 노트를 봅니다.

```bash
cd site && HIDDEN_TEXT_SEED=7 HIDDEN_TEXT_NOTES=20000 npx vitest run \
  --config vitest.config.ts tests/unit/hidden-text-readers.test.ts
```

2026-12-26에 씨앗 1부터 13까지 2만 개씩, 모두 26만 개를 돌려 코드 밖에 남은 표시가 없었습니다. 이 대조는 생성기가 만드는 꼴만 봅니다. 통과가 "어긋남이 없다"의 증명은 아닙니다.

## 코드 안의 문법

코드 블록과 인라인 코드 안에 적은 문법은 Obsidian이 적힌 대로 보여 줍니다. 전처리기는 본문에서 문법을 찾기 전에 코드를 빼내 표시로 바꿔 두고, 변환이 끝나면 되돌립니다([preprocessor/src/code.rs](../../preprocessor/src/code.rs)의 `CodeMask`). 변환(그림, 임베드, 링크, 블록 ID, 형광펜, 콜아웃, 다이어그램), 링크 집계, 제목과 블록 ID 찾기, 임베드 검사가 모두 같은 글을 읽습니다.

알아 둘 것이 있습니다.

- **어디가 코드이고 수식인지는 발행에 쓰는 읽기 하나를 따릅니다**(아래 "수식"). 사이트가 받는 글도 그 읽기대로 고쳐 적으므로, 변환이 코드로 본 곳과 사이트가 코드로 그리는 곳이 같습니다. 숨긴 글과 달리 여기서 틀리면 모양이 틀어질 뿐이라 한 가지 읽기만 씁니다.
- **수식도 코드처럼 가려 둡니다.** 수식 안의 `[[ ]]`, `==`, 목록이나 인용처럼 생긴 줄은 변환되지 않습니다(d32, n08, n19).
- **형광펜 안의 코드와 수식은 적은 그대로 나갑니다**(c14, n32). 위키링크의 표시 이름 안의 코드는 아직 그렇지 않아서, 코드에 든 `<`가 `&lt;`로 보입니다(d41).
- **콜아웃과 그림 임베드 바로 다음 줄.** 전처리기는 둘을 HTML로 써 넣습니다. 빈 줄 없이 이어 쓴 다음 줄을 사이트는 그 HTML의 일부로 읽습니다. 마크다운이 풀리지 않고, 코드로 적은 태그가 진짜 태그로 들어갑니다(g16, e30). 고치기 전까지는 콜아웃과 그림 다음에 빈 줄을 둡니다.
- **없는 노트로 가는 링크의 표시 이름이 백틱으로 시작하거나 끝나는 경우.** 링크가 글자로 풀리면서 그 백틱이 옆의 백틱과 붙어 코드의 범위가 달라집니다.
- **표의 줄에 백슬래시 없이 적은 `[[노트|이름]]`.** Obsidian 도움말은 표 안에서 `|` 앞에 백슬래시를 붙이라고 합니다. 붙이지 않으면 사이트는 링크를 먼저 풀어 `|`를 없애므로 표의 칸 수가 Obsidian과 달라집니다.
- **`: `로 시작하는 줄.** 사이트에서만 정의 목록이 되어 그 위의 목록 항목을 끝냅니다(t01).
- **검색 색인과 미리보기.** 코드 안의 `[[ ]]`에서도 대괄호를 벗겨 싣습니다. 보이는 글자가 조금 다를 뿐 숨긴 글과는 무관합니다.

## 수식

Obsidian은 `$` 사이에 적은 것을 수식으로 조판합니다. 도움말에는 두 꼴만 적혀 있습니다. `$$`만 적은 두 줄 사이의 블록과, 문장 안의 `$…$`입니다. 금액의 `$`가 수식인지, `$$`를 글과 같은 줄에 쓰면 어떻게 되는지는 적혀 있지 않습니다. 그래서 수식 줄의 기대 가운데 여럿은 도움말 밖에서 왔습니다. 문법 표의 "도움말에 없는 기대"가 그 줄들이고, 무엇에 기댔는지는 아래 "근거"에 있습니다.

### 수식은 전처리기가 정합니다

어느 `$`가 수식인지는 전처리기가 한 번 정합니다([preprocessor/src/math.rs](../../preprocessor/src/math.rs)). 사이트의 렌더러는 `$$…$$`만 수식으로 읽고, `$` 하나는 언제나 글자로 둡니다(`site/src/lib/render.ts`의 `singleDollarTextMath: false`). 전에는 렌더러가 `$` 둘을 보이는 대로 짝지어서, 금액 둘 사이의 글이 수식으로 조판됐습니다.

전처리기는 세 가지를 합니다.

1. 수식과 코드가 어디인지 읽습니다(`math::reading`).
2. 링크, 형광펜, 콜아웃 같은 변환이 도는 동안 수식과 코드를 가려 둡니다(`CodeMask`).
3. 변환이 끝난 글에서, 수식을 사이트가 읽는 꼴로 고쳐 적습니다(`math::for_the_site`).

| 노트에 적은 것 | 발행된 글 |
| --- | --- |
| 문장 안의 `$x$`, 글과 같은 줄에 쓴 `$$x$$` | `$$x$$`. 여러 줄에 걸친 식은 한 줄로 잇습니다 |
| 혼자 한 줄을 쓰는 `$$x$$`, 다른 글 없이 여러 줄에 걸친 `$$…$$` | `$$` 줄, 식, `$$` 줄로 된 블록 |
| `$$`와 같은 줄에 식을 붙여 쓴 블록 | 식을 제 줄로 옮긴 블록 |
| 붙여 쓴 두 수식 `$a$$b$` | 두 수식 사이에 보이지 않는 글자(`&#8288;`)를 넣습니다 |
| 수식이 아닌 `$` | 그대로 둡니다. 다른 `$`와 붙어 있을 때만 역슬래시를 붙입니다 |

이 약속에서 따라 나오는 것이 있습니다.

- 전처리기를 거치지 않은 글을 렌더러(`renderMarkdown`)에 주면 `$x$`는 수식이 아닙니다. 렌더러의 테스트에서 수식을 쓸 때는 `$$x$$`로 적습니다.
- 그림 아래 설명만은 아직 `$` 하나를 수식으로 읽습니다. 설명에 금액을 둘 적으면 그 사이가 수식이 됩니다(n29).
- 사이트 규칙 문서([harness/rules/site.md](../../harness/rules/site.md))에는 이 약속이 아직 없습니다. 보호 경로라서 변경 창에서 더합니다.

### 읽는 규칙

| 규칙 | 근거 | 시험 글 |
| --- | --- | --- |
| `$$`만 적은 줄이 블록을 열고, 다음 `$$` 줄이 닫습니다. 사이에는 빈 줄을 포함해 무엇이든 들어갑니다 | 도움말 | n02, n19, n20, n27 |
| 닫지 않은 블록은 그 블록이 든 인용이나 목록 항목의 끝까지, 그 밖에서는 노트 끝까지 갑니다. 뒤에 아무것도 없는 `$$` 한 줄은 글자입니다 | 다른 구현의 설명 | n30, n34 |
| 혼자 한 줄을 쓰는 `$$식$$`은 블록입니다. 글 줄 사이에 있어도 같습니다 | 포럼에 적힌 규칙 | n07, n26 |
| 여는 `$$` 뒤에 이어 쓴 글은 식의 시작입니다. 그 뒤로 `$`가 처음 나오는 줄에 `$`가 줄 끝의 `$$`뿐이면 그 줄이 블록을 닫고, `$$` 앞의 글은 식의 끝입니다. 중괄호 안의 `$`와 역슬래시를 붙인 `\$`는 세지 않습니다 | 다른 구현의 설명. 가운데 줄의 `$`는 아래 "알아 둘 것" | n21, n22, n23, n24 |
| 문장 안의 수식은 여는 `$` 바로 뒤와 닫는 `$` 바로 앞에 공백이 없습니다. 닫는 `$` 바로 뒤가 숫자면 닫지 않습니다. 여는 `$` 다음에 처음 나오는 `$`가 닫지 못하면 여는 `$`는 글자이고, 그다음 `$`부터 다시 읽습니다 | 다른 구현의 설명 | n06, n09, n10, n25 |
| 역슬래시를 붙인 `$`는 글자입니다. 수식 안에서도 같습니다 | 다른 구현의 설명 | n11, n14 |
| 수식은 제 문단이나 표의 칸 안에서 끝납니다. 그 안에서는 줄을 넘을 수 있고, 다른 수식에 붙여 쓸 수 있습니다 | 다른 구현의 설명 | n15, n16 |
| 줄 가운데에서 열고 닫지 않은 `$$`는 글자입니다 | 사용자 보고 | n35 |
| 코드와 수식 가운데 먼저 시작한 쪽이 다른 쪽을 품습니다 | 코드가 먼저일 때는 도움말, 수식이 먼저일 때는 이 저장소의 판단 | n12, l24 |
| 글에 그대로 적은 주소(`https://…`) 안의 `$`는 수식을 열지 않습니다 | 이 저장소의 판단 | n13 |
| `$$…$$` 사이의 `$` 하나는 그 식의 일부입니다(`\text{if $x > 0$}`) | 블록에서는 도움말의 꼴에서 따라 나옵니다. 한 줄에 쓴 꼴은 이 저장소의 판단 | n27 |
| 마크다운식 링크의 글 안에서는 수식을 조판하고, 위키링크의 표시 이름 안에서는 글자로 둡니다 | 사용자 보고 | n17, n18 |
| 두 보기가 다르게 그리는 꼴은 읽기 보기를 따릅니다 | 포럼에 적힌 규칙 | |

### 근거

문법 표의 "도움말에 없는 기대"가 쓰는 이름과, 그 뒤에 있는 글입니다. 2026-12-26에 읽었습니다. 어느 것도 Obsidian 앱에서 확인하지 않았습니다.

| 이름 | 무엇 |
| --- | --- |
| 도움말 | [Advanced formatting syntax](https://obsidian.md/help/advanced-syntax)의 Math. `$$` 줄 사이의 블록과 문장 안의 `$…$`, 두 꼴만 적혀 있습니다 |
| 포럼에 적힌 규칙 | Obsidian 포럼의 [Block Math Syntax discrepancy between editor and reading mode (LaTeX)](https://forum.obsidian.md/t/113922)의 첫 글과 [Discrepancy between handling of math blocks in live preview and reading view](https://forum.obsidian.md/t/44319)의 답입니다. 블록은 혼자 한 줄을 쓰는 `$$식$$`과 `$$` 줄 사이에 쓴 꼴 둘뿐이고("Anything else should NOT be interpreted as a math block."), 두 보기가 다르면 읽기 보기가 맞으며("the reader is correct"), 편집 보기를 읽기 보기에 맞추겠다고("We will align live preview to reader.") 적혀 있습니다. 두 글은 같은 이름(WhiteNoise)으로 적혔고, 여기서는 Obsidian 쪽의 입장으로 읽었습니다. 글쓴이의 소속은 확인하지 않았습니다 |
| 다른 구현의 설명 | Obsidian의 해석기를 따라 만든 다른 프로젝트의 PR 설명입니다([schmayterling/hibi#715](https://github.com/schmayterling/hibi/pull/715)). 글쓴이는 `$` 하나의 규칙을 Obsidian 1.13.7의 `app.js`에서 읽었다고 적었습니다. 이 저장소에서는 그 말을 확인하지 않았습니다. 문장 안 수식의 규칙은 Pandoc 설명서의 `tex_math_dollars`와 같습니다 |
| 사용자 보고 | Obsidian 포럼의 사용자 글입니다. [링크의 글 안에 든 수식](https://forum.obsidian.md/t/119757)은 읽기 보기가 마크다운식 링크에서는 조판하고 위키링크의 표시 이름에서는 글자로 둔다고 합니다. [닫지 않은 `$$`](https://forum.obsidian.md/t/119755)는 읽기 보기가 글자로 둔다고 합니다 |
| 출처 없이 아는 동작 | 줄 가운데에 쓴 `$$식$$`을 Obsidian이 가운데에 따로 놓인 식으로 보여 준다는 것입니다(n28). 근거로 삼을 글을 찾지 못했습니다 |
| 이 저장소의 판단 | Obsidian이 어떻게 읽는지 알려 주는 글이 없어 여기서 정한 것입니다. 주소 안의 `$`(n13)는 사이트의 렌더러가 주소를 끝까지 링크로 만들기 때문에 그렇게 정했습니다 |

포럼에 적힌 규칙과 다른 구현의 설명은 한 곳에서 어긋납니다. 포럼의 글은 `$$`와 같은 줄에 식을 붙여 쓴 꼴을 블록으로 치지 않습니다. 다른 구현의 설명은 Obsidian의 해석기가 그 꼴을 블록으로 읽는다고 합니다(`$$ a`가 블록을 열고 `x + y$$`가 닫습니다). 이 저장소는 뒤쪽을 따랐습니다. 실제 글이 그 꼴로 적혀 있기 때문입니다. 운영 사이트에서 깨져 보이던 수식 하나가 각주에 이 꼴로 적은 식이었습니다(n24).

### 알아 둘 것

- **줄 가운데에 쓴 `$$식$$`**은 문장 안 수식으로 나옵니다. 가운데에 따로 놓이지 않습니다(n28).
- **`$$`로 시작하는 줄은 블록을 엽니다.** 문단의 첫 줄이 `$$5 이상`처럼 시작하고 닫는 `$$`가 없으면, 그 뒤의 글이 인용이나 목록 항목의 끝까지, 그 밖에서는 노트 끝까지 수식이 됩니다. Obsidian도 그렇게 읽는다고 합니다(다른 구현의 설명). 빌드는 아직 이것을 알리지 않습니다.
- **금액 바로 뒤에 공백 없이 `$`가 붙은 글이 오면 수식이 됩니다.** `$5 [글](https://x/$u)`에서는 `5 [글](https://x/`가 수식입니다. 위의 문장 안 규칙이 그렇습니다.
- **`$$` 줄에 식을 붙여 쓴 블록의 가운데 줄에 중괄호 밖의 `$`가 있으면 블록이 닫히지 않습니다.** 닫는 줄을 찾지 못해 뒤의 글까지 수식이 됩니다. `\text{… $x$ …}`처럼 중괄호 안에 적은 `$`와 역슬래시를 붙인 `\$`는 괜찮습니다. 수식 안에는 그 밖의 `$`가 올 일이 없어서, 달라지는 것은 수식으로 쓰지 않은 글뿐입니다. 다른 구현의 설명대로라면 Obsidian은 이런 블록도 `$$`로 끝나는 다음 줄에서 닫습니다. 2026-12-26에 그렇게 바꿔 보고 되돌렸습니다. 지금의 짝 찾기는 `$$` 줄이 블록을 닫았는지 여는지를 해석기에 묻기 전에 어림하는데, 그 규칙으로 어림하면 `$$` 줄로 닫은 블록 뒤에 오는 블록의 마지막 줄(`\end{aligned}$$`)을 앞 블록의 닫는 `$$` 줄과 짝지어 뒤 블록을 깨뜨렸습니다(`math.rs`의 `a_block_after_another_is_a_block_of_its_own`). 따르려면 닫는 줄을 해석기가 알려 준 블록의 범위 안에서 찾도록 바꿔야 합니다.
- **`$$`만 적은 닫는 줄을 빈칸 네 개 이상 들여쓰면 닫지 못합니다.** 블록이 뒤의 글까지 이어집니다. 식과 `$$`를 한 줄에 쓴 닫는 줄은 그렇게 들여써도 식 하나로 읽습니다.
- **주소를 따로 정의하는 링크**(`[글]`과 `[글]: 주소`)의 글 안에 든 수식은 고쳐 적지 않아서 글자로 나옵니다. 고쳐 적으면 그 글로 정의를 찾지 못하게 되기 때문입니다.
- **그림과 다이어그램의 설명 안의 금액**은 수식으로 읽힐 수 있습니다(n29).
- **`\label`, `\eqref`와 `\ce`**는 그대로 "아직 다름"입니다(n04, n05). 사이트의 조판기가 모르는 명령입니다.
- **한 글에서 읽기를 256번 넘게 고쳐야 하면** 남은 곳은 다시 읽지 않고 정합니다. 금액이 그만큼 많이 한 문단에 든 글에서만 일어납니다.

### 지키는 장치

- **문법 표의 줄.** 수식 갈래(n01부터 n35)와 d32입니다.
- **Rust 테스트.** `math.rs`의 단위 테스트가 규칙마다 읽기와 고쳐 적기를 봅니다.
- **수식 대조.** [site/tests/unit/math-readers.test.ts](../../site/tests/unit/math-readers.test.ts)가 어떻게 읽혀야 하는지를 미리 아는 노트를 무작위로 600편 만들어, 실제 전처리기로 발행하고 사이트의 렌더러로 그립니다. 수식마다 한 번씩, 적은 TeX 그대로, 블록인지 문장 안인지까지 맞게 그려졌는지를 봅니다. 금액과 코드가 글자로 남았는지, 조판 오류나 남은 `$$`가 없는지도 봅니다. 문단, 표, 제목, 인용, 목록, 각주, 콜아웃 안에 수식, 금액, 코드, 주소, 링크, 형광펜을 섞습니다. 씨앗이 고정돼 있어 매번 같은 노트를 봅니다.

`math.rs`, `code.rs`, `site/src/lib/render.ts`를 고치거나 두 해석기 가운데 하나의 버전을 올릴 때는 대조를 넓혀 돌립니다.

```bash
cd site && MATH_READERS_SEED=7 MATH_READERS_NOTES=5000 npx vitest run \
  --config vitest.config.ts tests/unit/math-readers.test.ts
```

`MATH_READERS_REPORT=<파일>`을 붙이면 어떤 꼴을 몇 번 봤는지와 어긋난 노트를 그 파일에 적습니다. 2026-12-26에 마지막 코드로 씨앗 1부터 10까지 5,000편씩, 모두 50,000편을 돌려 어긋남이 없었습니다. 이 대조도 생성기가 만드는 꼴만 봅니다. 처음 돌렸을 때 읽기의 결함 여섯 가지를 찾았고, 모두 `math.rs`의 단위 테스트로 남겼습니다. 블록을 닫는 줄의 규칙을 바꿔 보았을 때는(위 "알아 둘 것") 600편 가운데 13편과 18편에서 걸렸습니다.

## 블록 ID

Obsidian은 블록에 이름을 붙이는 방법을 둘 적어 두었습니다(도움말 [Internal links](https://obsidian.md/help/links)의 "Link to a block in a note", 2026-12-26에 읽음). 문단은 줄 끝에 빈칸과 `^id`를 붙이고, 구조가 있는 블록(목록, 인용, 콜아웃, 표)은 앞뒤를 빈 줄로 띄운 줄에 `^id`를 따로 씁니다. 이름에는 영문자, 숫자, 하이픈만 씁니다.

| 노트에 적은 것 | 이름이 가리키는 것 | 발행된 글 |
| --- | --- | --- |
| 줄 끝의 `^id` (`문단 글 ^id`, `- 항목 ^id`) | 그 줄 | `^id` 자리에 보이지 않는 자리표(`<span id="^id">`)를 둡니다 |
| 블록 아래, 앞뒤를 빈 줄로 띄우고 따로 쓴 `^id` | 바로 앞의 블록 전체: 표, 목록, 인용, 콜아웃, 코드 블록, 수식 블록 | 그 블록 앞에 보이지 않는 자리표(`<div id="^id">`)를 두고, `^id` 줄은 지웁니다 |

- **자리표는 블록 앞에 둡니다.** `[[노트#^id]]`로 온 사람이 표의 첫 줄에 닿습니다. `^id`가 적힌 자리에 두면 표 아래에 닿습니다.
- **어디까지가 앞의 블록인지는 해석기가 정합니다**([preprocessor/src/blocks.rs](../../preprocessor/src/blocks.rs)). 목록, 코드 블록, 수식 블록은 안에 빈 줄을 품을 수 있어서, 빈 줄로 끊어 읽으면 블록의 뒤쪽만 잡힙니다. 수식 블록의 범위는 수식을 읽은 그 해석(`math::top_level_blocks`)을 씁니다.
- **임베드 `![[노트#^id]]`는 이름이 가리키는 것을 실습니다.** 따로 쓴 `^id`면 블록 전체가 제 줄에 실립니다(e17, e32). 줄 끝의 `^id`면 그 줄입니다(e03, e16).

알아 둘 것

- **인용이나 목록 항목 안에 따로 쓴 `^id`**(`> ^id`)는 앞의 블록을 찾지 않습니다. 그 자리에 자리표만 두고, 임베드에는 블록이 실리지 않습니다(인용 안이면 `>` 한 글자가 남습니다). 전부터 그랬습니다.
- **여러 줄로 적은 문단의 끝에 붙인 `^id`**는 마지막 줄만 가리킵니다. 임베드하면 그 줄만 실립니다. Obsidian은 문단 전체를 싣습니다. 전부터 그랬고, 표에 줄이 없습니다.
- **앞에 아무 블록이 없는 `^id` 줄**, 표나 문단에 빈 줄 없이 붙여 쓴 `^id` 줄은 글자로 남습니다.
- **코드 블록과 수식 블록 아래의 `^id`**는 도움말이 꼽은 블록(목록, 인용, 콜아웃, 표)에 들지 않습니다. 같은 방식으로 읽힌다고 보고 그렇게 했습니다(f05, 출처 없이 아는 동작).
- **다른 노트를 통째로 임베드하면** 그 노트의 자리표도 함께 실립니다. 두 노트가 같은 `^id`를 쓰면 한 쪽에 같은 이름이 둘 생깁니다.

지키는 장치는 문법 표의 f01부터 f05, e03, e16, e17, e32와 `blocks.rs`의 단위 테스트, `preprocessor/tests/block_ref_test.rs`입니다.

## 일하는 법

### "아직 다른 것" 하나를 같게 만들 때

1. 문법 표에서 줄을 고르고, 번호의 링크를 따라 시험 글을 읽습니다. 그 줄의 검사는 `contract.mjs`에서 번호로 찾습니다.
2. 고칩니다. 글을 읽고 바꾸는 쪽은 `preprocessor/src/`, 그리는 쪽은 `site/src/lib/render.ts`입니다.
3. 그 줄만 돌려 봅니다. 전처리기를 고쳤으면 먼저 다시 빌드합니다.

   ```bash
   cargo build --release --manifest-path preprocessor/Cargo.toml
   cd site && npx vitest run --config vitest.config.ts tests/unit/syntax-contract.test.ts -t d05
   ```

4. 고쳐졌으면 판정이 "now matches Obsidian"이라며 실패합니다. `contract.mjs`에서 그 줄의 `status`를 `'same'`으로 바꾸고 `today`를 지운 뒤, 표를 다시 씁니다.

   ```bash
   node site/scripts/syntax/table.mjs --write
   ```

5. `just verify-fast`를 돌립니다. 같은 원인을 가진 다른 줄이 함께 고쳐졌으면 판정이 그 줄들도 알려 줍니다.

발행 결과를 직접 보고 싶으면 `SYNTAX_CONTRACT_KEEP=1`을 붙여 돌립니다. 임시 폴더를 지우지 않고 경로를 찍어 줍니다. 그 안의 `content/posts/<번호>.md`가 전처리기의 출력이고 `html/<번호>.html`이 렌더 결과입니다.

### 표에 없는 문법을 찾았을 때

표는 "지금까지 확인한 전부"이지 Obsidian 문법의 정의가 아닙니다. 빠진 것을 찾으면 줄을 더합니다.

1. 같은 갈래의 다음 번호로 `fixtures/vault/Syntax/<번호>.md`를 만듭니다. 머리말(frontmatter)은 다른 시험 글과 같게 두고, 본문에는 그 문법 한 가지만 적습니다. 번호는 다시 쓰지 않습니다.
2. `contract.mjs`에 줄을 더합니다. 검사에는 Obsidian이 하는 일을 적습니다. 도움말의 어느 쪽에서, 또는 앱에서 어떻게 확인했는지를 PR에 적습니다. 도움말에 없는 동작이면 무엇에 기댔는지를 `restsOn`에 적습니다(`contract.mjs`의 `GROUNDS`).
3. 지금 같게 나오면 `'same'`, 아니면 `'gap'`과 `today`(지금 사이트에서 어떻게 나오는지)를 적습니다. "아직 다름"으로 더하는 것은 이미 있던 어긋남을 드러내는 일이므로 검사를 약하게 하는 변경이 아닙니다.
4. 표를 다시 쓰고 `just verify-fast`를 돌립니다.

숨긴 글에 관한 줄이면 `hides: true`를 적고, 시험 글의 숨긴 부분마다 표식 단어를 넣습니다. 단어는 `contract.mjs`의 `hiddenMarker(번호)`가 만듭니다(예: `l01`은 `zqhidelab`). 빌드가 경고해야 하는 줄이면 `warns`에 경고문의 패턴을 줄 번호까지 적습니다.

줄 끝의 탭처럼 편집기가 모르는 사이에 지울 수 있는 글자가 그 줄의 핵심이면 `source`에 시험 글 원문이 지켜야 할 패턴을 적습니다(l27). 그 글자가 사라지면 검사는 그대로 통과하면서 아무것도 보지 않게 되기 때문입니다.

### 기대 동작이 틀렸을 때

Obsidian 앱에서 대조해 보니 검사가 틀렸으면 검사를 고칩니다. 무엇으로 확인했는지(Obsidian 버전, 화면)를 PR에 적습니다. 이것도 표를 바꾸는 일이므로 판정이 상태를 다시 맞추라고 알려 줄 수 있습니다.

## 근거와 한계

기대 동작은 Obsidian 공식 도움말의 다음 쪽을 따랐습니다(2026-12-25와 26에 읽음).

- [Obsidian Flavored Markdown](https://obsidian.md/help/obsidian-flavored-markdown)
- [Basic formatting syntax](https://obsidian.md/help/syntax)
- [Advanced formatting syntax](https://obsidian.md/help/advanced-syntax)
- [Internal links](https://obsidian.md/help/links)
- [Embed files](https://obsidian.md/help/embeds)
- [Callouts](https://obsidian.md/help/callouts)
- [Properties](https://obsidian.md/help/properties)
- [Tags](https://obsidian.md/help/tags)
- [Embed web pages](https://obsidian.md/help/embed-web-pages)
- [Accepted file formats](https://obsidian.md/help/file-formats)
- [Bases syntax](https://obsidian.md/help/bases/syntax)

알고 써야 할 한계는 이렇습니다.

- **앱에서 직접 대조하지 않았습니다.** 도움말에 적힌 동작을 검사로 옮겼고, 도움말에 없는 세부는 알려진 동작에 기댔습니다. `fixtures/vault/Syntax` 폴더를 Obsidian에서 볼트로 열면 줄마다 Obsidian이 실제로 어떻게 그리는지 볼 수 있습니다. 다르면 "기대 동작이 틀렸을 때"의 순서를 따릅니다. 자모가 풀린 파일 이름을 보는 d21의 대상 노트만은 저장소에 없고 판정이 돌 때 만들어집니다(`contract.mjs`의 `GENERATED_NOTES`).
- **숨긴 글의 규칙은 도움말과 사용자 보고에 기댑니다.** 두 보기가 주석을 어디서 끝내는지를 앱에서 보지 못했습니다. 주석 안의 수식, 표시 이름 안의 코드, 여는 펜스 뒤 낱말의 주석이 특히 그렇습니다. 모르는 곳에서는 더 숨기는 쪽을 골랐으므로, 틀렸다면 숨기지 않아도 될 글을 숨긴 것입니다.
- **수식의 규칙은 대부분 도움말 밖에서 왔습니다.** 포럼의 글과 다른 구현의 설명에 기댔고, 몇 가지는 이 저장소가 정했습니다. 줄마다 무엇에 기댔는지는 문법 표의 "도움말에 없는 기대"와 "수식"의 근거에 있습니다.
- **시험 글은 문법을 하나씩 봅니다.** 실제 글에서 여러 문법이 겹칠 때의 동작은 다 덮지 못합니다. 숨긴 글과 수식에 한해서만 대조가 겹친 꼴을 무작위로 봅니다.
- **실제 볼트에서 무엇이 얼마나 쓰이는지는 알려 주지 않습니다.** 판정은 시험 글만 읽습니다. 표에 없는 문법이 실제 글에 쓰였는지 찾는 감지기는 아직 없습니다.
- **판정 밖인 줄이 있습니다.** 바깥 도구로 그려야 하는 다이어그램 줄은 이 판정이 돌리지 않습니다. 문법 표의 "판정 밖"에 이유와 함께 적혀 있습니다.
- **속성(frontmatter)은 이 표에 없습니다.** 어떤 속성을 읽는지는 전처리기의 규칙 문서([harness/rules/preprocessor.md](../../harness/rules/preprocessor.md))가 다룹니다.
- **소리와 영상 첨부는 자리 표시 파일입니다.** `attachment/sample.mp3`, `sample.mp4`는 재생되지 않습니다. 재생기를 만들 때 진짜 파일로 바꿉니다.
- **Obsidian이 바뀌면 표도 바꿔야 합니다.** 새 문법이 생기면 "표에 없는 문법을 찾았을 때"의 순서로 더합니다.

## 소유자가 정할 것

아래는 고치기 전에 방향이 정해져야 하는 줄입니다. 정해지기 전까지 검사는 제안입니다.

| 정할 것 | 걸린 줄 |
| --- | --- |
| 범위: Obsidian 본체의 문법만 대응하고, 커뮤니티 플러그인 문법은 빌드가 알리기만 할지 | x01, x02, x03 |
| 엔터 한 번을 줄바꿈으로 볼지 (Obsidian의 "엄격한 줄바꿈" 설정값에 맞춤) | a03 |
| 움직이는 기능(검색 결과, Bases, 캔버스)을 공개 사이트에 어떻게 실을지 | e14, e15, e24, e25 |
| 글에 적은 원시 HTML(`<script>`, `<style>`, `onclick`, `javascript:`, `<iframe>`)을 어디까지 통과시킬지 | p04, p05, p06, e21 |
| 없는 노트로 가는 링크를 표시만 할지, 빌드 오류로 할지 | d17 |
| 다른 사이트 임베드(유튜브, 트윗)와 `obsidian://` 주소 | e19, e20, d23 |
| 본문의 `#태그`를 태그 페이지로 이을지 | r01, r02 |
| 사이트가 더한 정의 목록과 약어 풀이를 둘지 | t01, t02 |
| 숨긴 글의 규칙: 두 보기 가운데 한쪽이라도 숨기면 숨기고, 끝을 정할 수 없으면 노트 끝까지 숨기는 것. 그때 경고만 하고 발행을 이어 갈지(지금), 발행을 멈출지 | l03, l06, l14, l19~l26, l28 |

## 문법 표

<!-- syntax-table:start -->
<!-- 이 구간은 site/scripts/syntax/contract.mjs에서 만듭니다. 손으로 고치지 말고 `node site/scripts/syntax/table.mjs --write`를 돌립니다. -->

### 한눈에

| 구분 | 가짓수 | 옵시디언과 같음 | 아직 다름 |
| --- | ---: | ---: | ---: |
| 옵시디언 공식 문법 | 191 | 164 | 27 |
| 옵시디언 설정에 따라 달라지는 것 | 1 | 0 | 1 |
| 공개 사이트의 처리를 정해야 하는 것 | 23 | 12 | 11 |
| 사이트가 더한 것 | 3 | 0 | 3 |
| 커뮤니티 플러그인 문법 | 3 | 0 | 3 |
| 합계 | 221 | 176 | 45 |

### 아직 다른 것: 옵시디언 공식 문법 (27)

| 번호 | 갈래 | 문법 | 지금 사이트에서는 |
| --- | --- | --- | --- |
| [c12](../../fixtures/vault/Syntax/c12.md) | 강조 | 역슬래시로 형광 끄기 | `<mark>` 태그가 글자로 보입니다. |
| [d18](../../fixtures/vault/Syntax/d18.md) | 링크 | 첨부 파일로 가는 링크 \(임베드 아님\) | 링크가 되지 않고 파일 이름 글자만 나옵니다. |
| [d41](../../fixtures/vault/Syntax/d41.md) | 링크 | 표시 이름 안의 코드에 든 \< | 표시 이름 안의 코드에 든 `<`가 `&lt;`로 보입니다. |
| [e09](../../fixtures/vault/Syntax/e09.md) | 임베드 | 바깥 그림 크기 \!\[글\|100\]\(주소\) | 너비가 적용되지 않고 설명이 `글\|100`으로 나옵니다. |
| [e10](../../fixtures/vault/Syntax/e10.md) | 임베드 | 소리 \!\[\[파일\.mp3\]\] | 재생기가 없고 파일 이름 글자만 나옵니다. |
| [e11](../../fixtures/vault/Syntax/e11.md) | 임베드 | 영상 \!\[\[파일\.mp4\]\] | 재생기가 없고 파일 이름 글자만 나옵니다. |
| [e12](../../fixtures/vault/Syntax/e12.md) | 임베드 | PDF \!\[\[문서\.pdf\]\] | 문서가 실리지 않고 파일 이름 글자만 나옵니다. |
| [e13](../../fixtures/vault/Syntax/e13.md) | 임베드 | PDF 쪽과 높이 \#page\=3\&height\=400 | 문서가 실리지 않고 파일 이름 글자만 나옵니다. |
| [e14](../../fixtures/vault/Syntax/e14.md) | 임베드 | 캔버스 \!\[\[보드\.canvas\]\] | 파일 이름 글자만 나옵니다. |
| [e15](../../fixtures/vault/Syntax/e15.md) | 임베드 | 베이스 \!\[\[표\.base\]\] | 파일 이름 글자만 나옵니다. |
| [e18](../../fixtures/vault/Syntax/e18.md) | 임베드 | 임베드 안의 임베드 | 안쪽 임베드가 풀리지 않고 `!` 뒤에 링크로 나옵니다. |
| [e22](../../fixtures/vault/Syntax/e22.md) | 임베드 | avif 그림 | 그림이 실리지 않고 파일 이름 글자만 나옵니다. |
| [e26](../../fixtures/vault/Syntax/e26.md) | 임베드 | 그림에 붙은 \#outline 같은 꼬리 | 그림이 실리지 않고 파일 이름 글자만 나옵니다. |
| [e30](../../fixtures/vault/Syntax/e30.md) | 임베드 | 그림 임베드 바로 다음 줄\(빈 줄 없이\)의 글 | 다음 줄이 그림 태그에 붙은 HTML로 읽혀 마크다운이 풀리지 않습니다. 백틱이 글자로 보이고, 코드로 적은 `<b>`가 태그로 들어갑니다. |
| [g04](../../fixtures/vault/Syntax/g04.md) | 인용·콜아웃 | 제목 없는 콜아웃은 종류 이름이 제목 | 제목 줄(종류 이름)이 없습니다. |
| [g07](../../fixtures/vault/Syntax/g07.md) | 인용·콜아웃 | 콜아웃 안의 콜아웃 | 안쪽 콜아웃이 인용문이 되고 `[!todo]`가 글자로 보입니다. |
| [g09](../../fixtures/vault/Syntax/g09.md) | 인용·콜아웃 | 모르는 종류는 note 모양으로 | 콜아웃이 되지 않고 인용문에 `[!종류]`가 글자로 보입니다. |
| [g12](../../fixtures/vault/Syntax/g12.md) | 인용·콜아웃 | 목록 안의 콜아웃 | 콜아웃이 되지 않고 인용문에 `[!note]`가 글자로 보입니다. |
| [g14](../../fixtures/vault/Syntax/g14.md) | 인용·콜아웃 | 콜아웃 제목 안의 문법 | 제목의 `**굵게**`는 글자 그대로, 링크는 태그 글자로 보입니다. |
| [g16](../../fixtures/vault/Syntax/g16.md) | 인용·콜아웃 | 콜아웃 바로 다음 줄\(빈 줄 없이\)의 글 | 다음 줄이 콜아웃 태그에 붙은 HTML로 읽혀 마크다운이 풀리지 않습니다. 백틱이 글자로 보이고, 코드로 적은 `<b>`가 태그로 들어갑니다. |
| [h05](../../fixtures/vault/Syntax/h05.md) | 목록 | 다른 글자로 표시한 할 일 \[?\] \[\-\] | 체크박스가 되지 않고 `[?]`, `[-]` 글자 그대로 나옵니다. |
| [k04](../../fixtures/vault/Syntax/k04.md) | 각주 | 인라인 각주 \^\[글\] | 각주가 되지 않고 `^[글]` 글자 그대로 나옵니다. |
| [n04](../../fixtures/vault/Syntax/n04.md) | 수식 | \\label 과 \\eqref \(MathJax 기능\) | `\label`, `\eqref`가 빨간 글자로 보입니다. |
| [n05](../../fixtures/vault/Syntax/n05.md) | 수식 | 화학식 \\ce \(mhchem\) | `\ce`가 빨간 글자로 보입니다. |
| [n18](../../fixtures/vault/Syntax/n18.md) | 수식 | 표시 이름 \[\[노트\|이름\]\] 안의 \$ 는 글자 (도움말 밖) | 표시 이름 안의 `$…$`가 수식으로 조판됩니다. |
| [n28](../../fixtures/vault/Syntax/n28.md) | 수식 | 줄 가운데에 쓴 \$\$식\$\$ (도움말 밖) | 문장 안 수식으로 나옵니다. 가운데에 따로 놓이지 않습니다. |
| o02 | 다이어그램 | mermaid 노드를 노트로 잇기 \(internal\-link\) (판정 밖) | 다이어그램은 그려지지만 노드가 링크가 아닙니다. |

### 아직 다른 것: 옵시디언 설정에 따라 달라지는 것 (1)

| 번호 | 갈래 | 문법 | 지금 사이트에서는 |
| --- | --- | --- | --- |
| [a03](../../fixtures/vault/Syntax/a03.md) | 문단 | 엔터 한 번 줄바꿈 \(엄격한 줄바꿈 꺼짐이 기본\) | 두 줄이 공백 하나로 이어져 한 줄이 됩니다. |

### 아직 다른 것: 공개 사이트의 처리를 정해야 하는 것 (11)

| 번호 | 갈래 | 문법 | 지금 사이트에서는 |
| --- | --- | --- | --- |
| [d17](../../fixtures/vault/Syntax/d17.md) | 링크 | 없는 노트로 가는 링크 | 표시 없이 보통 글자로 나오고, 빌드가 알리지 않습니다. |
| [d23](../../fixtures/vault/Syntax/d23.md) | 링크 | obsidian:// 주소 | `obsidian://` 주소가 그대로 나갑니다. 방문자에게는 열리지 않습니다. |
| [e19](../../fixtures/vault/Syntax/e19.md) | 임베드 | 유튜브 \!\[\]\(주소\) | 깨진 그림(`<img>`)으로 나옵니다. |
| [e20](../../fixtures/vault/Syntax/e20.md) | 임베드 | 트윗 \!\[\]\(주소\) | 깨진 그림(`<img>`)으로 나옵니다. |
| [e24](../../fixtures/vault/Syntax/e24.md) | 임베드 | 검색 결과 \`\`\`query | 검색식이 코드 블록으로 보입니다. |
| [e25](../../fixtures/vault/Syntax/e25.md) | 임베드 | 베이스 코드 블록 \`\`\`base | 설정 글이 코드 블록으로 보입니다. |
| [p04](../../fixtures/vault/Syntax/p04.md) | HTML | \<script\> 는 실행되지 않아야 함 | `<script>`가 그대로 페이지에 들어가 실행됩니다. |
| [p05](../../fixtures/vault/Syntax/p05.md) | HTML | javascript: 링크와 onclick | `javascript:` 주소와 `onclick`이 그대로 나갑니다. |
| [p06](../../fixtures/vault/Syntax/p06.md) | HTML | \<style\> 은 페이지를 바꾸지 않아야 함 | `<style>`이 그대로 들어가 페이지 전체에 적용됩니다. |
| [r01](../../fixtures/vault/Syntax/r01.md) | 태그 | 본문의 \#태그 | 보통 글자로 나옵니다. 태그 페이지로 이어지지 않습니다. |
| [r02](../../fixtures/vault/Syntax/r02.md) | 태그 | 겹친 태그 \#상위/하위 | 보통 글자로 나옵니다. 태그 페이지로 이어지지 않습니다. |

### 아직 다른 것: 사이트가 더한 것 (3)

| 번호 | 갈래 | 문법 | 지금 사이트에서는 |
| --- | --- | --- | --- |
| [n29](../../fixtures/vault/Syntax/n29.md) | 수식 | 그림 설명 안의 금액 | 그림 아래 설명에서 두 `$` 사이가 수식으로 조판됩니다. 그림 아래에 설명을 보이는 것은 사이트가 더한 동작입니다. |
| [t01](../../fixtures/vault/Syntax/t01.md) | 사이트 확장 | "용어 / : 뜻" 은 옵시디언에서 그냥 글 | 정의 목록(`<dl>`)으로 나옵니다. 사이트가 일부러 더한 동작입니다. |
| [t02](../../fixtures/vault/Syntax/t02.md) | 사이트 확장 | \*\[약어\]: 풀이 는 옵시디언에서 그냥 글 | 약어 풀이(`<abbr>`)로 나옵니다. 사이트가 일부러 더한 동작입니다. |

### 아직 다른 것: 커뮤니티 플러그인 문법 (3)

| 번호 | 갈래 | 문법 | 지금 사이트에서는 |
| --- | --- | --- | --- |
| [x01](../../fixtures/vault/Syntax/x01.md) | 플러그인 | Dataview 코드 블록 | 알림 없이 질의가 코드 블록으로 보입니다. |
| [x02](../../fixtures/vault/Syntax/x02.md) | 플러그인 | Dataview 인라인 식 | 알림 없이 식이 인라인 코드로 보입니다. |
| [x03](../../fixtures/vault/Syntax/x03.md) | 플러그인 | Templater 명령 | 알림 없이 명령이 글자로 보입니다. |

### 옵시디언과 같은 것 (176)

| 갈래 | 문법 |
| --- | --- |
| 문단 (3) | [a01](../../fixtures/vault/Syntax/a01.md) 빈 줄로 문단 나누기<br>[a02](../../fixtures/vault/Syntax/a02.md) 줄 끝 공백 두 칸 줄바꿈<br>[a04](../../fixtures/vault/Syntax/a04.md) \<br\>과 \&nbsp; |
| 제목 (2) | [b01](../../fixtures/vault/Syntax/b01.md) \# \~ \#\#\#\#\#\# 제목<br>[b02](../../fixtures/vault/Syntax/b02.md) 밑줄식 제목 \(\=\=\=, \-\-\-\) |
| 강조 (13) | [c01](../../fixtures/vault/Syntax/c01.md) 굵게 \*\* 와 \_\_<br>[c02](../../fixtures/vault/Syntax/c02.md) 기울임 \* 와 \_<br>[c03](../../fixtures/vault/Syntax/c03.md) 취소선 \~\~<br>[c04](../../fixtures/vault/Syntax/c04.md) 형광 \=\=<br>[c05](../../fixtures/vault/Syntax/c05.md) 굵게 안의 기울임<br>[c06](../../fixtures/vault/Syntax/c06.md) 굵고 기울임 \*\*\*<br>[c07](../../fixtures/vault/Syntax/c07.md) 역슬래시로 문법 끄기<br>[c08](../../fixtures/vault/Syntax/c08.md) 형광 색 \(\=\=🔴글\=\=\)<br>[c09](../../fixtures/vault/Syntax/c09.md) 한글 조사에 붙은 굵게<br>[c10](../../fixtures/vault/Syntax/c10.md) 형광 안의 굵게<br>[c11](../../fixtures/vault/Syntax/c11.md) 물결 하나는 취소선이 아님<br>[c13](../../fixtures/vault/Syntax/c13.md) 한글 조사에 붙은 기울임<br>[c14](../../fixtures/vault/Syntax/c14.md) 형광 안의 코드에 든 \<, \& |
| 링크 (37) | [d01](../../fixtures/vault/Syntax/d01.md) 위키링크 \[\[노트\]\]<br>[d02](../../fixtures/vault/Syntax/d02.md) 표시 이름 \[\[노트\|이름\]\]<br>[d03](../../fixtures/vault/Syntax/d03.md) 제목으로 \[\[노트\#제목\]\]<br>[d04](../../fixtures/vault/Syntax/d04.md) 하위 제목 사슬 \[\[노트\#제목\#하위\]\]<br>[d05](../../fixtures/vault/Syntax/d05.md) 같은 글의 제목 \[\[\#제목\]\]<br>[d06](../../fixtures/vault/Syntax/d06.md) 블록으로 \[\[노트\#\^id\]\]<br>[d07](../../fixtures/vault/Syntax/d07.md) 같은 글의 블록 \[\[\#\^id\]\]<br>[d08](../../fixtures/vault/Syntax/d08.md) 확장자를 붙인 \[\[노트\.md\]\]<br>[d09](../../fixtures/vault/Syntax/d09.md) 폴더 경로 \[\[폴더/노트\]\]<br>[d10](../../fixtures/vault/Syntax/d10.md) 대소문자가 다른 \[\[노트\]\]<br>[d11](../../fixtures/vault/Syntax/d11.md) 마크다운식 내부 링크 \[글\]\(노트\.md\)<br>[d12](../../fixtures/vault/Syntax/d12.md) 마크다운식 내부 링크와 제목<br>[d13](../../fixtures/vault/Syntax/d13.md) 꺾쇠로 감싼 경로 \[글\]\(\<노트\.md\>\)<br>[d14](../../fixtures/vault/Syntax/d14.md) 바깥 링크<br>[d15](../../fixtures/vault/Syntax/d15.md) 주소만 쓴 링크<br>[d16](../../fixtures/vault/Syntax/d16.md) 꺾쇠 자동 링크<br>[d19](../../fixtures/vault/Syntax/d19.md) 표 안의 위키링크 \(\\\| 로 이름\)<br>[d20](../../fixtures/vault/Syntax/d20.md) 한글 이름 노트<br>[d21](../../fixtures/vault/Syntax/d21.md) 자모가 풀린\(NFD\) 파일 이름<br>[d22](../../fixtures/vault/Syntax/d22.md) 참조식 링크 \[글\]\[ref\]<br>[d24](../../fixtures/vault/Syntax/d24.md) 인라인 코드 안의 \[\[ \]\]는 그대로<br>[d25](../../fixtures/vault/Syntax/d25.md) \`\`\` 코드 블록 안의 \[\[ \]\]는 그대로<br>[d26](../../fixtures/vault/Syntax/d26.md) \~\~\~ 코드 블록 안의 \[\[ \]\]는 그대로<br>[d27](../../fixtures/vault/Syntax/d27.md) 백틱 4개 블록 안의 \`\`\` 와 \[\[ \]\]<br>[d28](../../fixtures/vault/Syntax/d28.md) 목록 안 들여쓴 코드 블록의 \[\[ \]\]<br>[d29](../../fixtures/vault/Syntax/d29.md) 이름에 \# 이 든 표시 \[\[노트\#제목\|이름\]\]<br>[d30](../../fixtures/vault/Syntax/d30.md) 하위 제목으로 바로 \[\[노트\#하위\]\]<br>[d31](../../fixtures/vault/Syntax/d31.md) 코드 안의 \[\[ \]\]는 링크로 세지 않음<br>[d32](../../fixtures/vault/Syntax/d32.md) 수식 안의 \[\[ \]\]는 수식의 일부<br>[d33](../../fixtures/vault/Syntax/d33.md) 공개되지 않은 노트로 가는 \[글\]\(노트\.md\)는 파일 이름을 내보내지 않음<br>[d34](../../fixtures/vault/Syntax/d34.md) 확장자 없는 마크다운식 링크 \[글\]\(노트\)<br>[d35](../../fixtures/vault/Syntax/d35.md) 마크다운식 링크의 블록 \[글\]\(노트\.md\#\^id\)<br>[d36](../../fixtures/vault/Syntax/d36.md) 같은 글의 제목으로 가는 마크다운식 링크 \[글\]\(\#제목\)<br>[d37](../../fixtures/vault/Syntax/d37.md) 마크다운식 링크도 백링크와 그래프에 셈<br>[d38](../../fixtures/vault/Syntax/d38.md) 임베드된 글 안의 \[\[\#제목\]\]은 그 글의 제목으로 감<br>[d39](../../fixtures/vault/Syntax/d39.md) 폴더가 맞지 않는 경로 \[\[다른 폴더/노트\]\]는 그 노트가 아님<br>[d40](../../fixtures/vault/Syntax/d40.md) 글 안에 대괄호·그림·굵은 글이 든 마크다운식 링크 |
| 임베드 (17) | [e01](../../fixtures/vault/Syntax/e01.md) 노트 전체 \!\[\[노트\]\]<br>[e02](../../fixtures/vault/Syntax/e02.md) 제목 아래만 \!\[\[노트\#제목\]\]<br>[e03](../../fixtures/vault/Syntax/e03.md) 블록 하나 \!\[\[노트\#\^id\]\]<br>[e04](../../fixtures/vault/Syntax/e04.md) 그림 \!\[\[그림\.png\]\]<br>[e05](../../fixtures/vault/Syntax/e05.md) 그림 너비 \|100<br>[e06](../../fixtures/vault/Syntax/e06.md) 그림 크기 \|100x145<br>[e07](../../fixtures/vault/Syntax/e07.md) 그림 설명 \|글<br>[e08](../../fixtures/vault/Syntax/e08.md) 바깥 그림 \!\[글\]\(주소\)<br>[e16](../../fixtures/vault/Syntax/e16.md) 목록 항목 블록 \!\[\[노트\#\^id\]\]<br>[e17](../../fixtures/vault/Syntax/e17.md) 표에 단 블록 ID \!\[\[노트\#\^id\]\]<br>[e21](../../fixtures/vault/Syntax/e21.md) \<iframe\> 웹 페이지<br>[e23](../../fixtures/vault/Syntax/e23.md) 표 안의 그림 \(\\\| 로 크기\)<br>[e27](../../fixtures/vault/Syntax/e27.md) 하위 제목 아래만 \!\[\[노트\#하위\]\]<br>[e28](../../fixtures/vault/Syntax/e28.md) 제목 아래만 임베드할 때 코드 블록 안의 \# 줄은 제목이 아님<br>[e29](../../fixtures/vault/Syntax/e29.md) 코드 안의 \!\[\[ \]\]는 그대로<br>[e31](../../fixtures/vault/Syntax/e31.md) 임베드도 확장자·대소문자·폴더가 달라도 같은 노트<br>[e32](../../fixtures/vault/Syntax/e32.md) 인용에 단 블록 ID \!\[\[노트\#\^id\]\] |
| 블록 ID (5) | [f01](../../fixtures/vault/Syntax/f01.md) 문단 끝의 \^id<br>[f02](../../fixtures/vault/Syntax/f02.md) 표 아래 따로 쓴 \^id<br>[f03](../../fixtures/vault/Syntax/f03.md) 목록 항목의 \^id<br>[f04](../../fixtures/vault/Syntax/f04.md) 목록, 인용, 콜아웃 아래 따로 쓴 \^id<br>[f05](../../fixtures/vault/Syntax/f05.md) 코드 블록, 수식 블록 아래 따로 쓴 \^id (도움말 밖) |
| 인용·콜아웃 (10) | [g01](../../fixtures/vault/Syntax/g01.md) 인용 \><br>[g02](../../fixtures/vault/Syntax/g02.md) 겹친 인용 \> \><br>[g03](../../fixtures/vault/Syntax/g03.md) 콜아웃 기본<br>[g05](../../fixtures/vault/Syntax/g05.md) 제목만 있는 콜아웃<br>[g06](../../fixtures/vault/Syntax/g06.md) 접히는 콜아웃 \- 와 \+<br>[g08](../../fixtures/vault/Syntax/g08.md) 종류 별칭 \(summary, hint, check, help, caution, fail, error, cite …\)<br>[g10](../../fixtures/vault/Syntax/g10.md) 종류는 대소문자 무관<br>[g11](../../fixtures/vault/Syntax/g11.md) 콜아웃 안의 문법<br>[g13](../../fixtures/vault/Syntax/g13.md) 코드 블록 안의 콜아웃 문법은 그대로<br>[g15](../../fixtures/vault/Syntax/g15.md) 콜아웃 안의 그림 |
| 목록 (5) | [h01](../../fixtures/vault/Syntax/h01.md) 글머리 \-, \*, \+<br>[h02](../../fixtures/vault/Syntax/h02.md) 번호 1\. 과 1\)<br>[h03](../../fixtures/vault/Syntax/h03.md) 겹친 목록<br>[h04](../../fixtures/vault/Syntax/h04.md) 할 일 \[ \] 와 \[x\]<br>[h06](../../fixtures/vault/Syntax/h06.md) 겹친 할 일 |
| 가로줄 (1) | [i01](../../fixtures/vault/Syntax/i01.md) \*\*\*, \-\-\-, \_\_\_, \* \* \* |
| 코드 (11) | [j01](../../fixtures/vault/Syntax/j01.md) 인라인 코드<br>[j02](../../fixtures/vault/Syntax/j02.md) 백틱이 든 인라인 코드<br>[j03](../../fixtures/vault/Syntax/j03.md) 언어를 적은 코드 블록<br>[j04](../../fixtures/vault/Syntax/j04.md) \~\~\~ 코드 블록<br>[j05](../../fixtures/vault/Syntax/j05.md) 들여쓴 코드 블록<br>[j06](../../fixtures/vault/Syntax/j06.md) 백틱 4개 안의 백틱 3개<br>[j07](../../fixtures/vault/Syntax/j07.md) 모르는 언어 이름<br>[j08](../../fixtures/vault/Syntax/j08.md) 인라인 코드 안의 \=\=, %%, \^id 는 그대로<br>[j09](../../fixtures/vault/Syntax/j09.md) \`\`\` 안의 \=\=, %% 는 그대로<br>[j10](../../fixtures/vault/Syntax/j10.md) \~\~\~ 안의 \=\=, %% 는 그대로<br>[j11](../../fixtures/vault/Syntax/j11.md) 대문자 언어 이름 |
| 각주 (3) | [k01](../../fixtures/vault/Syntax/k01.md) 각주 \[\^1\]<br>[k02](../../fixtures/vault/Syntax/k02.md) 이름 붙인 각주 \[\^note\]<br>[k03](../../fixtures/vault/Syntax/k03.md) 여러 줄 각주 |
| 주석 (28) | [l01](../../fixtures/vault/Syntax/l01.md) 한 줄 안의 %%주석%%<br>[l02](../../fixtures/vault/Syntax/l02.md) 여러 줄 %% 블록<br>[l03](../../fixtures/vault/Syntax/l03.md) 줄 중간에서 시작해 다음 줄에 끝나는 주석<br>[l04](../../fixtures/vault/Syntax/l04.md) %% 뒤에 글이 붙은 여러 줄 주석<br>[l05](../../fixtures/vault/Syntax/l05.md) HTML 주석 \<\!\-\- \-\-\><br>[l06](../../fixtures/vault/Syntax/l06.md) 닫지 않은 %% 는 끝까지 숨김<br>[l07](../../fixtures/vault/Syntax/l07.md) 인용 안의 주석<br>[l08](../../fixtures/vault/Syntax/l08.md) 코드 블록이 든 주석<br>[l09](../../fixtures/vault/Syntax/l09.md) 여러 줄 HTML 주석<br>[l10](../../fixtures/vault/Syntax/l10.md) 인라인 코드 옆의 주석<br>[l11](../../fixtures/vault/Syntax/l11.md) \~\~\~ 코드 블록 안의 %% 는 그대로<br>[l12](../../fixtures/vault/Syntax/l12.md) 주석이 든 노트를 임베드 \(통째, 제목, 블록\)<br>[l13](../../fixtures/vault/Syntax/l13.md) 주석 안의 링크는 링크로 세지 않음<br>[l14](../../fixtures/vault/Syntax/l14.md) 닫지 않은 \<\!\-\- 는 끝까지 숨김<br>[l15](../../fixtures/vault/Syntax/l15.md) 백슬래시를 붙인 \\%% 는 글자<br>[l16](../../fixtures/vault/Syntax/l16.md) 인용 안에서 닫지 않은 코드 블록 뒤의 주석<br>[l17](../../fixtures/vault/Syntax/l17.md) 코드 블록 안에 인용 꼴로 적은 펜스 줄 뒤의 주석<br>[l18](../../fixtures/vault/Syntax/l18.md) 목록 항목 안의 주석<br>[l19](../../fixtures/vault/Syntax/l19.md) 줄 중간에서 열고 닫지 않은 %% \(끝까지 숨기고 경고\)<br>[l20](../../fixtures/vault/Syntax/l20.md) 줄 중간에서 연 주석을 줄 처음의 %% 로 닫음 \(끝까지 숨기고 경고\)<br>[l21](../../fixtures/vault/Syntax/l21.md) 주석 안에서 연 코드 블록이 닫는 %% 를 넘어감 \(끝까지 숨기고 경고\)<br>[l22](../../fixtures/vault/Syntax/l22.md) 닫는 %% 에 백슬래시가 붙음 \(끝까지 숨기고 경고\)<br>[l23](../../fixtures/vault/Syntax/l23.md) 여러 줄에 걸친 인라인 코드 안의 %% \(끝까지 숨기고 경고\)<br>[l24](../../fixtures/vault/Syntax/l24.md) \$ 때문에 코드인지 수식인지 갈리는 자리의 %% \(끝까지 숨기고 경고\)<br>[l25](../../fixtures/vault/Syntax/l25.md) 주석을 지우면 양쪽 글자가 붙어 생기는 %% \(끝까지 숨기고 경고\)<br>[l26](../../fixtures/vault/Syntax/l26.md) 여는 펜스 뒤의 낱말에 든 주석<br>[l27](../../fixtures/vault/Syntax/l27.md) 닫는 펜스 뒤에 탭이 붙은 코드 블록 아래의 주석<br>[l28](../../fixtures/vault/Syntax/l28.md) 표의 머리줄로도 읽히는 줄에서 \| 를 낀 코드 안의 %% \(끝까지 숨기고 경고\) |
| 표 (5) | [m01](../../fixtures/vault/Syntax/m01.md) 기본 표<br>[m02](../../fixtures/vault/Syntax/m02.md) 정렬 :\-\- :\-\-: \-\-:<br>[m03](../../fixtures/vault/Syntax/m03.md) 표 안의 문법<br>[m04](../../fixtures/vault/Syntax/m04.md) 바깥 세로줄 없는 표<br>[m05](../../fixtures/vault/Syntax/m05.md) 표 안의 \\\| 글자 |
| 수식 (30) | [n01](../../fixtures/vault/Syntax/n01.md) 인라인 \$ \$<br>[n02](../../fixtures/vault/Syntax/n02.md) 블록 \$\$ \$\$<br>[n03](../../fixtures/vault/Syntax/n03.md) align 환경<br>[n06](../../fixtures/vault/Syntax/n06.md) 금액의 \$ 는 수식이 아님 (도움말 밖)<br>[n07](../../fixtures/vault/Syntax/n07.md) 한 줄에 쓴 \$\$식\$\$ (도움말 밖)<br>[n08](../../fixtures/vault/Syntax/n08.md) 수식 안의 \=\= 는 형광이 아님<br>[n09](../../fixtures/vault/Syntax/n09.md) 괄호, 굵은 글씨, 물결표 옆의 금액 (도움말 밖)<br>[n10](../../fixtures/vault/Syntax/n10.md) 표의 한 칸에 적은 두 금액 (도움말 밖)<br>[n11](../../fixtures/vault/Syntax/n11.md) 역슬래시를 붙인 \\\$ 는 글자 (도움말 밖)<br>[n12](../../fixtures/vault/Syntax/n12.md) 코드 안의 \$ 는 글자<br>[n13](../../fixtures/vault/Syntax/n13.md) 글에 적은 주소 안의 \$ (도움말 밖)<br>[n14](../../fixtures/vault/Syntax/n14.md) 수식 안의 \\\$ (도움말 밖)<br>[n15](../../fixtures/vault/Syntax/n15.md) 붙여 쓴 두 수식 \$a\$\$b\$ (도움말 밖)<br>[n16](../../fixtures/vault/Syntax/n16.md) 두 줄에 걸친 \$ \$ (도움말 밖)<br>[n17](../../fixtures/vault/Syntax/n17.md) 마크다운식 링크의 글 안의 수식 (도움말 밖)<br>[n19](../../fixtures/vault/Syntax/n19.md) 블록 수식 안의 \=\=, \[\[ \]\], 목록·인용 꼴의 줄<br>[n20](../../fixtures/vault/Syntax/n20.md) 블록 수식 안의 빈 줄<br>[n21](../../fixtures/vault/Syntax/n21.md) \$\$ 두 줄에 식을 붙여 쓴 블록 (도움말 밖)<br>[n22](../../fixtures/vault/Syntax/n22.md) 여는 \$\$ 뒤에 식을 이어 쓴 블록 (도움말 밖)<br>[n23](../../fixtures/vault/Syntax/n23.md) 닫는 \$\$ 앞에 식을 이어 쓴 블록 (도움말 밖)<br>[n24](../../fixtures/vault/Syntax/n24.md) 각주에 \$\$ 를 붙여 쓴 블록 \(둘째 줄을 들여쓰지 않음\) (도움말 밖)<br>[n25](../../fixtures/vault/Syntax/n25.md) 금액 뒤에 오는 수식 (도움말 밖)<br>[n26](../../fixtures/vault/Syntax/n26.md) 글 줄 사이에 따로 쓴 \$\$식\$\$ (도움말 밖)<br>[n27](../../fixtures/vault/Syntax/n27.md) 블록 수식 안의 \\text\{\$x\$\}<br>[n30](../../fixtures/vault/Syntax/n30.md) 인용과 목록 항목 안의 블록 수식<br>[n31](../../fixtures/vault/Syntax/n31.md) 콜아웃 안의 수식<br>[n32](../../fixtures/vault/Syntax/n32.md) 형광, 굵게, 기울임 안의 수식<br>[n33](../../fixtures/vault/Syntax/n33.md) 제목 안의 수식<br>[n34](../../fixtures/vault/Syntax/n34.md) 뒤에 아무것도 없는 \$\$ 한 줄은 글자 (도움말 밖)<br>[n35](../../fixtures/vault/Syntax/n35.md) 줄 가운데에서 열고 닫지 않은 \$\$ 는 글자 (도움말 밖) |
| 다이어그램 (2) | o01 mermaid 코드 블록 (판정 밖)<br>[o03](../../fixtures/vault/Syntax/o03.md) 다른 코드 블록 안에 예시로 적은 mermaid 펜스는 그리지 않음 |
| HTML (3) | [p01](../../fixtures/vault/Syntax/p01.md) 인라인 HTML 태그<br>[p02](../../fixtures/vault/Syntax/p02.md) HTML 안의 마크다운은 풀지 않음<br>[p03](../../fixtures/vault/Syntax/p03.md) \<details\> |
| 태그 (1) | [r03](../../fixtures/vault/Syntax/r03.md) 줄 처음의 \#태그 는 제목이 아님 |

### 도움말에 없는 기대 (21)

위의 표에서 "(도움말 밖)"이 붙은 줄입니다. 기대 동작이 Obsidian 도움말에 적혀 있지 않아 다른 곳에 기댔고, 어느 것도 앱에서 확인하지 않았습니다. Obsidian에서 시험 글을 열어 볼 때 이 줄부터 봅니다.

| 번호 | 문법 | 지금 | 기대가 기대는 곳 |
| --- | --- | --- | --- |
| [f05](../../fixtures/vault/Syntax/f05.md) | 코드 블록, 수식 블록 아래 따로 쓴 \^id | 같음 | 출처 없이 아는 동작 |
| [n06](../../fixtures/vault/Syntax/n06.md) | 금액의 \$ 는 수식이 아님 | 같음 | 다른 구현의 설명 |
| [n07](../../fixtures/vault/Syntax/n07.md) | 한 줄에 쓴 \$\$식\$\$ | 같음 | 포럼에 적힌 규칙 |
| [n09](../../fixtures/vault/Syntax/n09.md) | 괄호, 굵은 글씨, 물결표 옆의 금액 | 같음 | 다른 구현의 설명 |
| [n10](../../fixtures/vault/Syntax/n10.md) | 표의 한 칸에 적은 두 금액 | 같음 | 다른 구현의 설명 |
| [n11](../../fixtures/vault/Syntax/n11.md) | 역슬래시를 붙인 \\\$ 는 글자 | 같음 | 다른 구현의 설명 |
| [n13](../../fixtures/vault/Syntax/n13.md) | 글에 적은 주소 안의 \$ | 같음 | 이 저장소의 판단 |
| [n14](../../fixtures/vault/Syntax/n14.md) | 수식 안의 \\\$ | 같음 | 다른 구현의 설명 |
| [n15](../../fixtures/vault/Syntax/n15.md) | 붙여 쓴 두 수식 \$a\$\$b\$ | 같음 | 다른 구현의 설명 |
| [n16](../../fixtures/vault/Syntax/n16.md) | 두 줄에 걸친 \$ \$ | 같음 | 다른 구현의 설명 |
| [n17](../../fixtures/vault/Syntax/n17.md) | 마크다운식 링크의 글 안의 수식 | 같음 | 사용자 보고 |
| [n18](../../fixtures/vault/Syntax/n18.md) | 표시 이름 \[\[노트\|이름\]\] 안의 \$ 는 글자 | 아직 다름 | 사용자 보고 |
| [n21](../../fixtures/vault/Syntax/n21.md) | \$\$ 두 줄에 식을 붙여 쓴 블록 | 같음 | 다른 구현의 설명 |
| [n22](../../fixtures/vault/Syntax/n22.md) | 여는 \$\$ 뒤에 식을 이어 쓴 블록 | 같음 | 다른 구현의 설명 |
| [n23](../../fixtures/vault/Syntax/n23.md) | 닫는 \$\$ 앞에 식을 이어 쓴 블록 | 같음 | 다른 구현의 설명 |
| [n24](../../fixtures/vault/Syntax/n24.md) | 각주에 \$\$ 를 붙여 쓴 블록 \(둘째 줄을 들여쓰지 않음\) | 같음 | 다른 구현의 설명 |
| [n25](../../fixtures/vault/Syntax/n25.md) | 금액 뒤에 오는 수식 | 같음 | 다른 구현의 설명 |
| [n26](../../fixtures/vault/Syntax/n26.md) | 글 줄 사이에 따로 쓴 \$\$식\$\$ | 같음 | 포럼에 적힌 규칙 |
| [n28](../../fixtures/vault/Syntax/n28.md) | 줄 가운데에 쓴 \$\$식\$\$ | 아직 다름 | 출처 없이 아는 동작 |
| [n34](../../fixtures/vault/Syntax/n34.md) | 뒤에 아무것도 없는 \$\$ 한 줄은 글자 | 같음 | 다른 구현의 설명 |
| [n35](../../fixtures/vault/Syntax/n35.md) | 줄 가운데에서 열고 닫지 않은 \$\$ 는 글자 | 같음 | 사용자 보고 |

### 판정 밖 (2)

- o01 mermaid 코드 블록: 바깥 도구(`mmdc`)로 그려야 해서 이 검사에서 뺐습니다. 시험용 볼트의 `Notes/Post With Diagrams.md`를 전처리하는 단계가 봅니다.
- o02 mermaid 노드를 노트로 잇기 \(internal\-link\): 바깥 도구(`mmdc`)로 그려야 해서 이 검사에서 뺐습니다. 2026-12-26에 손으로 돌려 확인한 결과입니다.
<!-- syntax-table:end -->
