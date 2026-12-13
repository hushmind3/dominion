# 에이전트 기본기 현대화 (2026-12-13)

세 가지 기본기(웹 검색 · 도구 출력 문맥 압축 · 위임 작업 메모)를 현재 계약에 맞게
다시 세우고, 실제로 호출되지 않던 하네스 프롬프트 자리를 정리한 기록이다.

## 1. 웹 검색 — 구조화된 결과, 공급자별 실패 사유

`web_search`는 마커 문자열을 쪼개는 대신 실제 HTML/XML 리더로 응답을 읽는다.

| 경로 | 형식 | 얻는 필드 | 쓰임 |
| --- | --- | --- | --- |
| DuckDuckGo HTML (`html.duckduckgo.com/html/`) | HTML, `tl` 파서 | 제목·URL·스니펫 | 1순위 |
| DuckDuckGo Lite (`lite.duckduckgo.com/lite/`) | HTML, `tl` 파서 | 제목·URL·스니펫 | 1순위(다른 호스트) |
| Bing RSS (`www.bing.com/search?format=rss`) | RSS, `roxmltree` | 제목·URL·설명·게시일(RFC2822→RFC3339) | 2순위(DDG가 0건일 때만 결과에 포함) |
| DuckDuckGo Instant Answer (`api.duckduckgo.com/?format=json`) | JSON | 요약·관련 주제 | 3순위(위 경로가 모두 0건일 때) |

DuckDuckGo 두 엔드포인트는 서로 다른 호스트라 한쪽이 막혀도 다른 쪽이 답한다.
Bing RSS는 DuckDuckGo가 0건일 때만 결과에 들어가고, DuckDuckGo가 결과를 냈을 때는
같은 URL의 빈 스니펫·게시일을 채우는 역할만 한다. 한국어 질의에 무관한 페이지를
돌려주는 RSS가 실제 출처를 밀어내지 않게 하기 위해서다.

실측(2026-12-13, 이 개발 환경): `html.duckduckgo.com`과 `lite.duckduckgo.com` 모두
reqwest(rustls) 요청에 HTTP 403을 돌려주고, 같은 주소가 `curl`로는 200이었다.
TLS 지문 기반 차단으로 보이며 브라우저 UA·헤더·HTTP/1.1 강제로도 바뀌지 않았다.
그래서 이 환경에서는 Bing RSS가 실제로 결과를 낸다(시도 내역에 403 사유가 남는다).
한국어 질의에서 Bing RSS는 결과 품질이 고르지 않다(`부산 날씨` → 무관한 중국어 페이지).
사용자 네트워크에서 DDG가 열려 있으면 이 문제는 드러나지 않는다.

- 도구 결과: `{query, source, provider, results:[{title,url,snippet,publishedAt,provider}],
  count, attempts:[{provider,ok,count,error}]}`.
- 스니펫·게시일이 없는 공급자는 `null`로 남는다. 없는 값을 만들어 넣지 않는다.
- 스폰서 블록(`result--ad`)과 검색엔진 내부 리다이렉션은 출처로 쓰지 않는다
  (`uddg=`는 실제 목적지로 푼다).
- 한 개도 확정하지 못하면 빈 성공이 아니라 오류를 돌려주고, 오류 문장에 공급자별
  사유(HTTP 상태·캡차 차단·item 없음 등)를 담는다.
- 테스트용 `DOMINION_WEB_SEARCH_TEST_ENDPOINT`(루프백 HTTP 전용)는 그대로 유지한다.

키가 필요 없는 경로만 기본값으로 둔다. 키가 필수인 대안은 코드에 넣지 않았고,
도입 시 `.env` 이름과 무료 한도는 아래와 같다(2026-10~12월 각 공급자 가격 페이지 기준).

| 대안 | `.env` | 무료 한도 | 유료 | 비고 |
| --- | --- | --- | --- | --- |
| Brave Search API | `DOMINION_SEARCH_BRAVE_KEY` | 월 $5 크레딧 ≈ 1,000회 | $5/1,000회 | 카드 등록·Brave 출처 표기 필요 |
| Tavily | `DOMINION_SEARCH_TAVILY_KEY` | 월 1,000 크레딧(기본 1,000회) | $0.008/크레딧 | 카드 불필요 |
| Serper (Google 결과 JSON) | `DOMINION_SEARCH_SERPER_KEY` | 가입 시 2,500회 1회성 | $1.00/1,000회~ | 카드 불필요 |
| Google Custom Search JSON API | — | 기존 고객 100회/일 | $5/1,000회 | 신규 가입 불가, 2027-01-01 종료 |

주의: Bing RSS(`format=rss`)는 문서화된 API가 아니라서 예고 없이 사라질 수 있다.
Microsoft는 Bing Search API를 종료했고 RSS 피드만 남아 있다. 그 경우에도 DuckDuckGo
HTML → Instant Answer 순서로 계속 동작한다.

## 2. 도구 출력 압축 — browser_*·github_* 포함

`edit_stale_read_context`가 읽기 도구의 오래된 관측을 줄일 때 `browser_control`,
`github_api`, `github_file_read`, `github_repositories`도 같은 예산 규칙에 넣었다.
이들은 JSON이므로 머리/꼬리를 자르는 대신 **구조를 유지한 채 긴 문자열만 줄인다**.

- 모든 키·숫자·불리언·배열 원소를 보존한다 → 브라우저 스냅샷의 `index`(관측 ref),
  GitHub 응답의 `number`·`sha`·`path`가 남는다.
- 문자열 안에 JSON이 들어 있으면(`github_api.body`) 한 겹 더 들어가서 같은 규칙을
  적용한다. 식별자를 통째로 잘라내지 않는다.
- 문자열 상한: `browser_control` 160자, 그 외 400자.
- 쓰기 영수증·승인·오류·최근 3개 관측은 지금처럼 그대로 둔다. 원본은 durable
  execution history에 남고, 압축 문구에 그 사실과 재조회 안내를 적는다.

## 3. 위임 작업 메모(plan.md)

`delegate_task`는 자식 작업마다 `<data_dir>/delegation-plans/<jobId>/plan.md`를 만든다.
소스 워크트리 밖이므로 격리 패치·사용자 저장소를 더럽히지 않는다.

- 파일 머리: 작업 ID·역할·작업 폴더·상위 세션·시작 시각, 이어서 `## 요청`(부모가 준
  프롬프트 원문), `## 수용 기준`, `## 단계`, `## 요구사항 변경 기록`.
- 자식은 `task_plan` 도구로 읽고 고친다. 경로는 모델 인자가 아니라 세션 기록
  (`delegationPlan`)에서 오므로 다른 작업의 메모나 임의 파일을 가리킬 수 없다.
- 자식 프롬프트에는 "착수 전 수용 기준·단계로 다듬고, 요구가 바뀌면 즉시 갱신하고,
  최종 답변에 계획 대비 완료/미완과 실제 확인 결과를 구분해 적으라"는 지령이 함께 간다.
- `task_plan`은 위임된 세션에만 카탈로그에 노출되고(읽기 전용 위임 포함), 짧은 도구
  목록·지연 발견으로 잘려도 작업 메모 도구는 최소 목록에 다시 넣는다.
- 부모는 `task_status`/`task_result` 응답의 `planPath`로 메모 위치를 확인할 수 있다.
- 빈 내용·20,000자 초과는 거부한다(잘린 계획은 지켜야 할 요구를 잃는다).

## 4. 호출되지 않던 하네스 프롬프트 정리

`harness_prompts`의 자리 중 저장소 전체에서 `effective`/`render`/`spec` 호출이 0건인
항목을 지웠다(사용자 편집 카탈로그에서도 사라진다).

- `chat.web_scope` — 웹 턴 안내는 `chat_context.rs`가 직접 만든다.
- `chat.reasoning_ko` — 한국어 추론 지령은 `chat_context.rs`가 직접 넣는다
  (`chat.lightweight_ko`는 이미 레거시 슬롯).
- `agent.adaptation_result` — 위치가 "미연결(레거시)"이던 적응 결과 문구.
- `decision.reviewer`, `decision.adaptation_planner` — 호출부가 사라진 판단 프롬프트.

살아 있는 자리의 죽은 위치 표기도 고쳤다: `identity.agent`(삭제된
`chat_prompt_sources.rs`), `decision.planner`(실제 호출부 `runtime/finalization.rs`).
