# 웹에서 학습하고 Ollama로 대화하기

## 한 번만 준비할 환경

같은 컴퓨터에서 Ollama를 실행하고 터미널에서 `ollama list`가 동작하는지 확인하세요. 로컬에 **Hugging Face 형식의 비양자화 텍스트 생성 모델**을 준비합니다. config.json, 토크나이저, Safetensors 가중치와 선형 q_proj·v_proj 층이 필요합니다. Ollama에서 가져올 수 있는 모델 구조인지 확인하세요. GGUF나 Ollama 모델 이름을 기본 경로로 지정할 수 없습니다.

저장소 루트에서 실행하세요. 아래 기본 모델 경로는 실제 디렉터리로 바꿉니다.

```bash
python3 -m venv .venv-train
.venv-train/bin/python -m pip install -r scripts/requirements-train.txt
export MJ_TRAIN_PYTHON="$PWD/.venv-train/bin/python"
export MJ_TRAIN_BASE="$HOME/models/my-llama"
export MJ_HUB_RUNTIME=ollama
export OLLAMA_HOST=http://127.0.0.1:11434
cargo run -- serve
```

학습 기능은 위처럼 로컬 Ollama와 기본 모델 경로를 지정하면 활성화됩니다. 학습 장치와 Ollama 추론 장치는 별도로 선택됩니다. 모델 전체를 FP32로 로드하고 병합본도 저장하므로 여유 메모리와 디스크를 확인하세요.

## 첫 학습

1. [허브](http://127.0.0.1:3210)의 **파인튜닝**에서 기본 모델 이름을 확인하세요.
2. [예제 파일](training-example.jsonl)을 선택하거나 UTF-8 JSONL 파일을 올립니다. 각 줄은 빈 문자열이 아닌 prompt와 response를 포함해야 합니다. 최대 1 MiB, 10,000행이며 질문과 답변을 합쳐 기본 512토큰 이내로 준비하세요.
3. 반복 횟수 1~20회, LoRA 랭크 2·4·8·16·32 중 하나와 학습 장치를 선택하세요. 처음에는 CPU로 작은 모델을 시험하세요. MPS와 CUDA는 해당 장치 및 PyTorch 지원이 필요합니다.
4. **학습 후 Ollama에 등록**을 누릅니다. 모델 로딩 중에는 0%가 유지될 수 있습니다. 전체 단계는 행 수 × 에포크 수입니다. 최근 손실은 현재 학습 예제 기준이며 번역 품질 점수가 아닙니다.
5. 학습이 끝나면 허브가 병합본으로 `ollama create`와 `ollama show`를 실행합니다. 확인에 성공하면 `llm:mj-<작업 UUID>` 별칭을 등록합니다. **새 모델로 대화하기**를 눌러 새 대화를 시작하세요. 기존 대화와 운영 별칭은 자동으로 옮겨지지 않습니다.

## 보관 및 문제 해결

- 허브 한 개에서 한 번에 하나만 실행합니다. 브라우저를 닫아도 학습이 계속됩니다. 서버를 재시작하면 진행 정보와 등록 재시도 버튼은 사라집니다. 등록에 성공한 별칭은 SQLite에 남습니다.
- 업로드한 원본의 임시 사본은 학습 프로세스 종료 후 삭제합니다. 비정상 종료 시 잔여 파일을 확인하세요. 병합 모델, 어댑터, 학습 기록, Modelfile은 `MJ_HUB_DATA_DIR/training/<작업 UUID>/`에 남습니다. 기본 데이터 폴더는 `.mj-local-llm-hub`입니다. 모델에는 학습 내용이 남을 수 있으므로 민감한 자료는 사용하지 마세요.
- **등록 실패** 시 Ollama 실행 상태, CLI 경로와 모델 형식을 확인한 뒤 새 작업을 시작하기 전에 **등록만 재시도**를 누르세요. 별도 모델 저장소를 사용한다면 허브와 Ollama 서버의 `OLLAMA_MODELS`를 같은 쓰기 가능한 디렉터리로 맞추세요. 서버 재시작 뒤에는 [수동 등록 안내](failover-training.md)를 참고하세요.
- **등록 완료**는 모델 목록 확인까지 의미합니다. 첫 대화에서 실제 추론 엔진이 로드됩니다. Metal 장치 접근 오류나 메모리 부족이 발생하면 Ollama 로그와 장치 상태를 확인하세요. CPU 학습을 선택해도 Ollama의 GPU 요구 사항은 바뀌지 않습니다.
- 허브의 별칭을 삭제해도 Ollama 모델과 학습 출력물은 유지됩니다. 디스크를 정리할 때는 필요한 결과를 먼저 백업하세요.
