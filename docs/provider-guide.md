# MJ Local LLM Hub 연결 가이드

번역 앱은 매번 같은 주소에 같은 모델 이름 `llm:translator`를 보냅니다. 운영자는 서버 설정에서 이 이름을 실제 모델에 연결합니다. 웹에서 등록한 설정은 즉시 적용됩니다. 환경변수를 바꿨다면 서버를 다시 시작하세요.

## 로컬 번역 환경 구성

[두 프로젝트의 역할](provider-architecture.md)을 참고하세요. [Muse](muse.md)는 현재 엔진과 함께 등록할 수 있습니다. 별칭 대화에서는 [용어와 최근 대화](context-management.md)를 선별할 수 있고, 그룹에서는 [장치 메모리 기준](hardware-routing.md)을 선택할 수 있습니다.

## 웹에서 바로 시작하기

1. 저장소 루트에서 `cargo run -- serve`를 실행하고 [로컬 허브](http://127.0.0.1:3210)의 **공급자 관리**를 엽니다. 외부 모델만 사용할 때는 로컬 모델 설치를 건너뛸 수 있습니다.
2. 별칭에 `translator`를 입력합니다. `llm:`은 허브가 붙입니다. 공급자와 실제 모델 ID를 지정하세요. OpenAI와 Gemini는 해당 API 키가 필요합니다. 로컬 모델은 현재 실행 중인 엔진에 설치돼 있어야 합니다.
3. **새 버전으로 적용**을 누르면 대화 목록에 반영됩니다. **연결 시험**은 선택한 한 모델에 짧은 메시지를 보내므로 외부 모델에서는 요금이 발생할 수 있습니다.
4. **편집**으로 모델이나 점수를 바꾸고 저장하면 이전 버전이 보관됩니다. **복원**은 해당 버전의 키와 설정을 다시 활성화합니다. 같은 별칭과 공급자에서 키를 비워 두면 현재 활성 키를 재사용하고, 없으면 환경변수를 확인합니다. **삭제**는 별칭의 모든 버전과 통계를 지웁니다.

## 저장 위치와 재시작 확인

| 항목 | 저장 위치와 동작 |
|---|---|
| macOS에서 직접 입력한 키 | 로그인 Keychain의 `com.mj.local-llm-hub.providers` 서비스에 버전별 UUID로 저장합니다. 같은 키를 재사용한 새 버전도 별도 항목을 가집니다. |
| 환경변수 키 | Keychain에 복사하지 않습니다. 재시작할 때도 환경변수를 제공하세요. macOS 외 환경에서는 키 입력란을 비우고 환경변수를 사용하세요. |
| 웹 설정과 사용량 | 기본 `.mj-local-llm-hub/providers.sqlite3`에 모델 버전, 활성 순서, 단가, 평가 점수, 그룹, 누적 요청·실패·토큰·비용·시간을 기록합니다. API 키와 대화 본문은 이 DB에 기록하지 않습니다. |
| 환경변수 별칭 | 웹에서 읽기 전용입니다. 별칭과 대상 모델이 같으면 사용량이 이어집니다. 웹에 저장한 별칭과 겹치면 시작 시 오류가 발생하므로 중복 이름을 변경하세요. |

1. 처음 실행할 때 `MJ_HUB_DATA_DIR`을 고정된 절대 경로로 지정하거나 매번 같은 디렉터리에서 실행하세요. 한 데이터 디렉터리에는 허브 한 개만 실행합니다.
2. 모델을 등록하고 연결 시험 후 요청 수와 버전을 확인합니다. 허브를 종료하고 다시 시작한 뒤 페이지를 새로고침해 같은 값이 표시되는지 확인하세요. 자동 생성한 허브 세션 토큰은 재시작 시 바뀝니다.
3. Keychain 접근 요청이 표시되면 실행한 허브인지 확인하세요. 키 저장에 실패하면 새 버전을 적용하지 않습니다. **키 또는 엔진 확인**이 표시되면 로그인 키체인 잠금, 환경변수 또는 실행 엔진을 확인하고 다시 시작하세요. 키를 잃었다면 편집에서 새 키를 입력하세요.
4. 별칭 삭제 시 해당 버전과 통계가 삭제됩니다. Keychain 삭제가 실패하면 다음 시작 때 다시 시도합니다. 공급자에서 키를 폐기하는 절차는 별도입니다.

DB만 다른 Mac에 복사하면 Keychain 키가 따라가지 않습니다. 이전 메모리 전용 버전에서 종료 전에 저장하지 못한 설정은 한 번 다시 등록해야 합니다. 허브 토큰으로 관리 API에 접근할 수 있으므로 신뢰할 수 있는 장치에서만 사용하세요.

## 자동 선택과 비용 확인

공급자 관리에서 같은 작업에 쓸 모델을 서로 다른 별칭으로 등록하고 **자동 선택 그룹**에 같은 이름을 입력하세요. 예를 들어 두 별칭에 `translation`을 입력합니다. 빈 그룹은 자동 선택에서 제외됩니다. 웹에서 **선택 후 새 대화**를 누르면 현재 기준으로 한 번 선택하고 이후 해당 별칭으로 대화합니다. 외부 모델 비교만으로 대화 내용이 전송되지는 않습니다.

API에서는 요청마다 다음 본문을 `POST /v1/chat/completions`로 보냅니다.

```json
{
  "model": "llm:auto",
  "messages": [{"role":"user","content":"こんにちは를 번역해 줘"}],
  "metadata": {"group":"translation","strategy":"quality","policy_profile":"local_only"}
}
```

| 기준 | 선택 방식 | 필요한 정보 |
|---|---|---|
| hardware | 로컬 예상 피크가 낮은 모델, GPU 우선 선택 가능 | 장치 총 메모리와 모델별 예상 피크 |
| cost · 기본값 | 입력과 출력 단가 합계가 가장 낮은 모델 | 100만 토큰당 USD 두 값. 무료로 계산할 때는 모두 0 |
| latency | 성공한 요청의 평균 응답 시간이 가장 짧은 모델 | 해당 버전의 성공 이력. 연결 시험도 포함 |
| quality | 입력한 평가 점수가 가장 높은 모델 | 같은 기준으로 평가한 점수 |

동점이면 별칭 오름차순으로 결정합니다. 조건을 만족하는 활성 모델이 없으면 HTTP 400을 반환합니다. 외부 모델은 `external_allowed` 요청에서만 후보가 됩니다. 대체 모델을 사용하려면 [자동 장애 전환](failover-training.md)을 명시적으로 켜세요. cost는 입력·출력 비중을 같게 보는 비교 기준이라 실제 최저 청구액을 보장하지 않습니다.

**사용량과 버전**에서 새로고침하면 별칭별 일반 대화와 시험 결과가 표시됩니다. 추정 비용은 (입력 토큰 × 입력 단가 + 출력 토큰 × 출력 단가) ÷ 1,000,000입니다. 단가나 공급자 토큰 정보가 빠진 성공 요청은 미산정으로 표시합니다. 스트리밍, 직접 모델 ID 호출, 임베딩은 제외합니다. 실제 결제액은 공급자 청구서에서 확인하세요.

파인튜닝 비교 시 학습 데이터 이름과 버전, 배포된 모델 ID, 동일한 평가셋에서 측정한 점수를 입력하세요. 학습은 [웹 업로드 및 자동 등록](web-training.md) 또는 [로컬 학습 CLI](failover-training.md)를 사용하세요. 품질 점수는 별도 평가 후 입력합니다.

[Kotlin · TypeScript · Python · Swift 호출 예제](../sdk/README.md)

## 1. 클라우드 모델 등록

Rust와 Cargo가 설치된 환경에서 저장소 루트로 이동하세요. 아래는 macOS zsh용입니다. 공급자 계정에서 사용 가능한 Chat Completions 모델 ID를 입력하세요. 클라우드 호출에는 해당 계정의 요금이 적용될 수 있습니다.

```zsh
export MJ_HUB_TOKEN=$(openssl rand -hex 32)
printf %s "$MJ_HUB_TOKEN" | pbcopy
read -rs 'OPENAI_API_KEY?OpenAI API key > ' && echo
read -rs 'GEMINI_API_KEY?Gemini API key > ' && echo
export OPENAI_API_KEY GEMINI_API_KEY
read 'OA_MODEL?OpenAI model ID > '
read 'GM_MODEL?Gemini model ID > '
export MJ_HUB_ROUTES="{\"translator\":\"llm:openai:$OA_MODEL\",\"reviewer\":\"llm:gemini:$GM_MODEL\"}"
cargo run -- serve
```

한 공급자만 쓴다면 해당 키와 모델만 입력하고 아래처럼 경로 하나만 등록하세요.

```zsh
export MJ_HUB_ROUTES="{\"translator\":\"llm:gemini:$GM_MODEL\"}"
```

키가 누락되면 시작이 중단됩니다. 클라우드 대화에는 LiteRT SDK가 필요 없습니다. 허브 토큰은 로컬 웹 페이지에도 전달되므로 신뢰할 수 있는 개인 장치에서 실행하고 포트를 외부에 공개하지 마세요.

## 2. 호출 확인

위 macOS 예제는 생성한 허브 토큰을 클립보드에 복사합니다. 다른 터미널의 Hub token 입력란에 붙여넣고 Enter를 누르세요. 공급자 키는 서버에서만 사용합니다.

```zsh
read -rs 'MJ_HUB_TOKEN?Hub token > ' && echo
pbcopy < /dev/null
curl -sS http://127.0.0.1:3210/v1/models -H "Authorization: Bearer $MJ_HUB_TOKEN"
curl -sS http://127.0.0.1:3210/v1/chat/completions \
  -H "Authorization: Bearer $MJ_HUB_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"model":"llm:translator","messages":[{"role":"user","content":"こんにちは를 한국어로 번역해 줘."}],"stream":false,"metadata":{"policy_profile":"external_allowed"}}'
```

응답의 `choices[0].message.content`에서 번역 결과를 확인하세요. `mj.provider`는 공급자, `mj.requested_model`은 별칭, `mj.resolved_model`은 공급자가 응답에 담은 모델입니다. `stream:true`는 SSE로 전달하며 이 부가 정보는 붙지 않습니다. 목록은 등록 상태만 보여줍니다. 실제 모델 접근 권한은 호출 시 확인됩니다.

## 3. 로컬로 전환

기존 [LiteRT 설치 안내](mj-llm-runtime.md)에 따라 모델을 준비하고 서버를 재시작하세요.

```zsh
export MJ_HUB_ROUTES='{"translator":"llm:mj-llm:mj-llm/qwen3-0.6b"}'
bash scripts/run-mj-llm-macos.sh "$MJ_LITERT_SDK_DIR" serve
```

Ollama에서는 `MJ_HUB_RUNTIME=ollama`와 함께 `{"translator":"llm:ollama:qwen3:8b"}`처럼 설치한 모델명을 지정합니다. 한 프로세스에서 로컬 엔진 하나와 여러 클라우드 모델을 함께 쓸 수 있습니다. 기존 모델 ID는 계속 선택된 로컬 엔진으로 연결됩니다.

## 4. 전송 정책과 오류

- 로컬 처리만 허용하려면 `metadata.policy_profile`을 `local_only`로 두세요. 클라우드 별칭은 정책이 없거나 외부 전송을 허용하지 않으면 HTTP 400으로 거절됩니다. 로컬 엔진 자체의 네트워크 설정은 별도로 관리하세요.
- 허브는 metadata를 제거하고 실제 모델명과 나머지 요청 필드를 공급자에 전달합니다. 민감한 대화나 첨부 자료를 포함하기 전에 전송 범위를 확인하세요. 장애 전환은 기본적으로 꺼져 있습니다.
- HTTP 401이면 허브 토큰을 확인하세요. 429는 공급자 요청 제한입니다. 502 응답의 공급자 상태가 401 또는 403이면 공급자 키와 접근 권한을 확인하세요.
- 웹의 별칭 대화는 /v1/chat/completions를 사용합니다. 일반 로컬 대화와 임베딩은 기존 경로를 사용합니다. 도구 호출과 출력 형식 지원은 모델에 따라 다릅니다.

[OpenAI Chat Completions](https://platform.openai.com/docs/api-reference/chat/create) · [Gemini OpenAI 호환 API](https://ai.google.dev/gemini-api/docs/openai)

## 5. 웹에서 모델 선택

1. [로컬 허브](http://127.0.0.1:3210)를 열어 대화 화면 위쪽에서 모델을 선택하세요. 별칭 옆에 공급자와 외부 전송 여부가 표시됩니다.
2. 외부 모델은 보낼 때마다 공급자와 대상 모델을 확인합니다. 취소하면 입력은 남고 전송하지 않습니다. 승인하면 현재 대화 전체가 전송됩니다.
3. 모델을 변경하면 새 대화를 시작합니다. 별칭 대화는 허브의 최근 대화에 저장되지 않으므로 필요한 답변은 전환 전에 복사하세요. 외부 공급자의 데이터 처리 정책은 별도로 적용됩니다.

## 6. 이미 배포한 파인튜닝 모델 연결

다음은 Ollama에 등록한 일본어 번역 모델의 예입니다. 실제 설치한 이름으로 바꾸세요.

```zsh
export MJ_HUB_RUNTIME=ollama
export MJ_HUB_ROUTES='{"translator":{"base":"llm:ollama:qwen3:8b","fine_tuned_model":"ja-ko:v2"}}'
cargo run -- serve
```

- `base`에서 공급자와 기본 모델을 지정합니다. `fine_tuned_model`에는 같은 공급자가 대화 요청에 받는 실제 모델 ID를 넣습니다. 파일 경로나 LoRA 가중치를 직접 읽지 않습니다.
- 허브는 항상 `ja-ko:v2`로 요청합니다. 실패해도 기본 모델로 바꾸지 않습니다. 기본 모델과의 학습 관계는 운영자가 설정한 정보입니다.
- 등록 목록에서는 `mj.base_model`과 `mj.target`을, 일반 대화 응답에서는 `mj.base_model`, `mj.fine_tuned_model`, `mj.resolved_model`을 확인하세요.
- 원래 모델로 되돌리려면 값을 `{"translator":"llm:ollama:qwen3:8b"}`로 변경하고 재시작하세요. 클라우드는 해당 계정에서 호환 API로 호출할 수 있는 모델 ID가 필요합니다.

## 7. 애플리케이션과 드라이버

[Kotlin SDK 예제](../sdk/kotlin/README.md)는 JDK 17 이상에서 동기식 텍스트 대화를 지원합니다. Rust는 `src/providers.rs`의 `ChatProvider`로 로컬 런타임과 클라우드의 대화 실행, 공급자 식별, 모델 정보 조회를 통합합니다. 새 공급자는 레지스트리의 연결 대상과 인증 방식도 함께 구현해야 합니다.
