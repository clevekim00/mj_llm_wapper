# 자동 장애 전환과 로컬 LoRA 학습

## 장애가 났을 때만 다른 모델 호출하기

기본값은 한 번만 호출합니다. 웹 공급자 관리에서 같은 그룹에 모델을 두 개 이상 등록하고 각 모델에 같은 기준의 평가 점수를 입력하세요. 다음 예제는 translation 그룹의 로컬 모델을 점수 순으로 시도합니다.

```bash
curl -sS http://127.0.0.1:3210/v1/chat/completions \
  -H "Authorization: Bearer $MJ_HUB_TOKEN" -H 'Content-Type: application/json' \
  -d '{"model":"llm:auto","stream":false,"messages":[{"role":"user","content":"こんにちは를 한국어로 번역해 줘"}],"metadata":{"policy_profile":"local_only","group":"translation","strategy":"quality","failover":true,"timeout_ms":60000}}'
```

고정 별칭에서는 순서를 직접 지정할 수 있습니다. 위 예제의 model을 `llm:translator`로 바꾸고 metadata를 다음처럼 교체하세요.

```json
{"policy_profile":"local_only","failover":["llm:backup","llm:spare"]}
```

- 첫 모델을 포함해 서로 다른 공급자·모델 조합을 최대 세 번 시도합니다. 명시한 별칭은 모두 등록돼 있고 전송 정책을 만족해야 합니다. 조건이 맞지 않으면 호출 전에 거절합니다.
- 런타임 연결 실패, 요청 시간 초과, 요청 제한과 클라우드 HTTP 500·502·503에서 다음 후보로 넘어갑니다. 인증 실패, 입력 오류, 출력 검증 실패에는 전환하지 않습니다.
- 남은 추론 시간을 남은 후보 수로 나눕니다. 각 시도는 해당 버전 통계에 별도로 기록됩니다. 성공 응답의 `mj.attempts`, `mj.provider`, `mj.resolved_model`로 확인하세요.
- `external_allowed`는 후보 공급자 여러 곳에 같은 내용을 전송할 수 있습니다. 타임아웃 이후에도 이전 요청이 처리돼 중복 과금될 수 있습니다.
- 일반 JSON 대화 전용입니다. 버전을 고정한 요청과 스트리밍은 전환을 지원하지 않습니다. 웹 대화는 화면에서 확인한 모델만 사용합니다.

```kotlin
val hub = LlmDriverManager.connect("llm:auto")
val answer = hub.auto("こんにちは를 번역해 줘", "translation", "quality", failover = true)
```

[다른 SDK 예제](../sdk/README.md)의 자동 선택 호출에서도 TypeScript 옵션에 `failover: true`, Python에 `failover=True`, Swift에 `failover: true`를 추가할 수 있습니다.

## 내 Mac에서 모델 학습하기

저장소 루트에서 실행합니다. 학습은 별도 Python 프로세스에서 진행하며 허브 서버나 클라우드 키가 필요 없습니다. 로컬에 저장된 Hugging Face 형식의 **비양자화 텍스트 생성 모델**을 준비하세요. 토크나이저와 Safetensors 가중치, 선형 q_proj·v_proj 층이 필요합니다. Ollama 캐시나 GGUF, LiteRT 모델 파일을 직접 입력할 수 없습니다.

```bash
python3 -m venv .venv-train
.venv-train/bin/python -m pip install -r scripts/requirements-train.txt
export MJ_TRAIN_PYTHON="$PWD/.venv-train/bin/python"
cargo run -- train --base "$HOME/models/my-llama" \
  --data docs/training-example.jsonl --output .mj-local-llm-hub/ja-ko-v1 \
  --epochs 3 --rank 8 --lr 0.0002 --max-length 512 --device cpu
```

- [예제 데이터](training-example.jsonl)는 동작 확인용 두 문장입니다. 실제 작업에는 사용 권한이 있는 UTF-8 JSONL을 준비하고 평가용 문장은 따로 보관하세요. 한 줄에 prompt와 response 문자열을 하나씩 넣습니다.
- 토크나이저에 대화 템플릿이 있으면 사용자 메시지에 적용합니다. 정답과 종료 토큰에만 손실을 계산합니다. 길이 제한을 넘으면 해당 줄에서 중단합니다.
- CPU가 기본이며 환경에 따라 mps 또는 cuda를 지정할 수 있습니다. FP32로 모델 전체를 읽고 병합본도 저장하므로 메모리와 디스크 여유를 확인하세요. 처음에는 작은 모델로 시작하세요.
- 기존 출력 디렉터리는 덮어쓰지 않습니다. 기본 가중치는 동결하고 q_proj·v_proj의 LoRA 행렬을 AdamW로 최적화합니다.

| 출력물 | 용도 |
|---|---|
| merged/ | 병합한 모델과 토크나이저. 별도 경로에 저장되며 원본은 유지됩니다. |
| lora.safetensors | 이 학습기의 A·B 행렬. PEFT 표준 어댑터 패키지는 아닙니다. |
| training.json | 학습 샘플 수, 단계, 설정과 에포크별 학습 손실 |
| Modelfile | Ollama에서 지원하는 모델의 가져오기용 초기 설정 |

## 평가 후 허브에서 사용하기

Ollama가 해당 구조와 가중치 형식을 지원하는 경우 다음 명령으로 가져오기를 시도할 수 있습니다. 모델별 대화 템플릿은 별도 확인하세요.

```bash
(cd .mj-local-llm-hub/ja-ko-v1 && ollama create ja-ko:v1 -f Modelfile)
ollama run ja-ko:v1 '다음 일본어를 업무용 한국어로 번역해 주세요. ご連絡ありがとうございます。'
MJ_HUB_RUNTIME=ollama cargo run -- serve
```

학습에 쓰지 않은 문장으로 기본 모델과 비교하세요. [공급자 관리](provider-guide.md)에서 같은 별칭에 새 버전을 추가하고 배포된 튜닝 모델 ID에 `ja-ko:v1`을 입력합니다. 학습 손실은 평가 점수로 자동 등록되지 않습니다. CLI 학습 후에는 직접 가져옵니다. [웹에서 학습](web-training.md)하면 Ollama 등록과 새 별칭 생성이 자동으로 진행됩니다. 운영 별칭 전환은 두 방식 모두 수동입니다.
