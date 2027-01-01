# PC 지식·스킬 작업 기록

## 2027-01-01 — 진행 중

- 사용자가 PC 실제 구현·로컬 모델 시연, 중간 커밋, HANDOFF 작성을 요청했다. 모바일 개발은 범위에서 제외했다.
- APP 원격 6개 브랜치를 기존 checkout 전환 없이 Git 객체로 조회했다. `feat/distill-spec-skill`의 실제 스킬 2개를 가져왔고 notebook의 수정 충돌·버전 저장 방식을 참고했다.
- 기존 4317은 유지했다. 자동 감시 스크립트가 추적 파일의 로컬 수정을 강제 복구해 작성된 연결 코드가 사라졌다. 원인을 확인하고 watcher 두 프로세스만 SIGSTOP한 뒤 연결 코드를 재적용했다. 사용자 데이터·기존 미추적 파일은 보존했다.
- Rust release check 성공. 신규 기능 실제 실행·시연은 아직 하지 않았다. 이후 검사 결과와 커밋을 이 문서에 누적한다.

- 감시기 supervisor가 프로세스를 자동 재생성해 단순 정지로는 부족했다. 기존 스크립트에 폴더별 `.dominion-local-development` 제외 검사를 추가하고 해당 표식을 작성했다. 감시기 교체 중 4317이 잠시 응답하지 않았으며 기존 release 실행 파일로 다시 LISTEN한 것을 확인했다. 기존 DB는 교체하지 않았다.
- 프런트 TypeScript 검사와 Vite production 빌드 성공. 새 기능 단위 테스트 실행 파일 컴파일 중이며 아직 결과를 확정하지 않았다.

- 1차 검사: Rust release check, TypeScript 검사, Vite build 성공. notebook 대상 단위 테스트 4개 통과(수정 충돌·복구·범위·근거·부가기능 차단). 이후 추가한 파일 재검증/스킬 테스트는 다음 단계에서 재실행한다.

- 1차 중간 커밋 `bd15fe212`를 남겼다. 실제 4317 새 release 및 API 응답을 확인했고 APP 스킬 두 개의 실제 파일 설치와 기존 15개 스킬 보존을 확인했다.
- 사용자 후속 지시: 작은 시연/테스트에 시간을 쓰지 말고 실제 제품 코드를 계속 작성할 것. 추가 스킬 단위 테스트 컴파일을 중단했다. 테스트 프로젝트/가짜 사용자 대화는 생성하지 않았다.
- 후속 코드: 실제 성공 journal에서 스킬을 정제하는 작업, 스킬 동봉 스크립트/자료 read_file/write_file, 본문 페이지 읽기, 기존 기억 수정 화면과 MD 이력 연결, 정제 상태 UI, 취소 재확인과 저우선순위 실행을 추가했다. 아직 실제 모델 작업으로 성공을 입증하지 않았다.

- 후속 소스 Rust release check와 TypeScript 검사 통과. 도구 응답에서 목록/저장 때 전체 문서를 반복 반환하던 비용을 없애고 색인·영수증과 페이지 읽기로 변경했다. 실제 모델 시연이나 새 기능의 시각 검증을 완료했다고 기록하지 않았다.

- 후속 구현 커밋 `53eea5b33`. 최신 Rust release build와 web production build 성공 후 기존 DB를 유지해 4317에 적용했다. health가 새 코드 커밋을 반환했다. 임시 소형 모델 시연용 provider는 비활성화했다. 실제 모델 업무 완주/시각 검증은 미완료로 남겼다.

## 현재 저장된 스킬로 자동 정제 연결

- 사용자 요청: 기본 본문 직접 참조를 없애고 수정한 실제 스킬을 자동 정제에 적용하며 기존 기능·커밋·HANDOFF를 유지한다.
- `skill_view`와 자동 프로젝트/업무 정제가 공통 resolver를 사용하도록 변경했다. 현재 범위의 활성 본문을 매번 읽으며, 모델 응답 후 버전과 활성 상태를 재확인하고 사용한 스킬 ID/revision을 작업 결과에 기록한다. 기본 파일은 최초 설치용으로만 유지한다.
- 별도 모델/가상 업무 시연은 추가하지 않았다. 이 변경의 현재 본문 조회·버전 변경·비활성·다른 범위 차단만 코드 회귀 검사로 확인한다.

- Rust release check 및 이번 연결의 단일 회귀 검사 통과. 변경한 저장 본문을 새 snapshot과 skill_view가 동일하게 읽고, 수정 전 snapshot/비활성/다른 범위/누락 스킬이 거부되는 것을 확인했다. 나머지 기존 테스트 전체나 모델 업무 완주는 다시 실행하지 않았다.

- `551a158da`에 현재 스킬 조회 연결과 회귀 검사·인계 문서를 커밋했다. release build 성공 후 기존 데이터 경로/작업 공간을 유지해 4317에 적용했고 health가 `551a158da`를 반환했다. 추가 모델 호출·가상 대화·사용자 스킬 수정은 없었다.

## 2027-01-02 — 실제 모델 검증과 회상 보완

- 격리 DB에서 실제 deepseek-v4.1-flash로 프로젝트 문서 생성·결정 변경·새 세션 회상 확인. 첫 새 세션 회상 실패 원인은 매우 높은 중요도의 옛 preference/procedure가 `always` 우선으로 상위 6슬롯을 채워 living Markdown 문서가 밀린 것이었다. 문서 이름이 요청에 있으면 해당 문서를 컨텍스트에 우선 삽입하도록 수정하고 mock/실제 모델로 재확인했다.
- 같은 격리 DB에서 files tool 성공 실행이 `skill_refine` 작업을 만들고 실제 모델이 완료하는 것까지 확인했다. 첫 시도는 기본 `skill-creator`가 단순 작업을 skip했으나, 자동 정제 모드 지침을 보완한 뒤 실제 모델이 `create-file-with-verified-readback` 스킬을 생성했고 새 세션에서 `skill_view`로 읽어 재사용해 `result4.txt`를 만들고 재읽기 검증까지 완료했다.
- PC-모바일 Tailscale 페어링 서버·UI와 Android APK 빌드는 docs/HANDOFF.md의 2027-01-02 절에 기록했다.
- 페어링 휴대폰 완료 요청에 PC 정체성(owner 지시·프로필·기억/리빙 MD·스킬)을 주입하고, `images`(jpeg/png/webp data URL) 비전 요청을 vision 선언 모델로 라우팅하도록 `/v1/chat/completions`를 보강했다. `/v1/chat/completions` 본문 한도를 64KiB→10MiB로 올렸다(실기기 스크린샷 413 원인). Android는 첨부 이미지를 1600px JPEG로 압축해 PC 엔진 요청에만 `images`로 보낸다. 격리 복사본에서 모델 교체(`deepseek-v4.1-flash`→`deepseek-v4-pro`→Cloudflare Llama-4-Scout)·데이터 폴더 복사 인스턴스에서 같은 정체성 회상을 확인했고, 실기기 Galaxy S25에서 텍스트 회상+실제 스크린샷 비전 답변을 확인했다. 자세한 결과와 한계는 docs/HANDOFF.md에 있다.
- 모바일 PC 하네스 공유를 추가했다. 페어링 폰의 텍스트 `dominion/free-auto` 완료 요청은 PC 채팅 엔진(세션·기억/리빙 MD·스킬·PC 도구·MCP·API 커넥터)으로 실행되어 `mobile-<device_id>` 세션에 저장되고, 승인 필요 작업은 `approval_required`로 안내한다. 실기기 Galaxy S25에서 PC 작업공간 `phone-api-proof.txt` 읽기 도구 실행을 확인했다(격리 복사본). DOMINION Cloud Google 로그인에 `prompt=select_account`를 복원했고, 최신 APK sha256은 `19b40360ce456e034584fef872109ff00be127ccdf7e3a77c4730159ca212042`다. 자세한 내용은 docs/HANDOFF.md.
