<p align="center"><img src="https://raw.githubusercontent.com/pcy200409/K-OMSI/branding/komsi/logo.png" alt="K-OMSI" width="470"></p>

<p align="center"><b>Thank you Developer</b><br>5879, Aviatree</p>

**K-OMSI Lite <버전>** - 그래픽카드 메모리가 모자라거나 프레임이 낮은 컴퓨터를 위한 K-OMSI의 가벼운 판입니다. 바탕은 [K-OMSI 0.4.32.17](https://github.com/pcy200409/K-OMSI/releases/tag/v0.4.32.17)입니다.

> **보통 K-OMSI가 잘 돌아가면 받을 필요가 없습니다.**
>
> **K-OMSI와 다른 새 폴더에 풀어 주세요.** 처음 켤 때 K-OMSI의 설정을 복사해 와서 가볍게 바꿉니다. K-OMSI의 설정은 그대로이고, 맵과 버스는 K-OMSI의 폴더를 같이 씁니다.
>
> **K-OMSI 0.4.32.10~0.4.32.17과 함께 탈 수 있습니다**(LAN 프로토콜 18).

> **비공식 포크입니다.** 공식 openOMSI(openOMSI.org)와 관계없는 독립 프로젝트입니다. 문제는 [K-OMSI Lite 이슈](https://github.com/pcy200409/K-OMSI-Lite/issues)로 알려 주세요. OMSI 2 정품이 설치되어 있어야 실행됩니다.

## 뺀 것

- 게임 안 OBIS 패널과 노선 받기, TACO 기록 플러그인 (OBIS 클라이언트는 따로 켜서 쓸 수 있습니다)
- C-ITS 경고 중 충돌·급커브·단속 카메라·구간 단속·권장 속도 (신호 잔여 시간은 남아 있습니다)
- 침수, 블랙아이스, 포트홀, 폭풍 정전, 지붕에 쌓이는 눈, 앞차 물보라
- 게임 안 오브젝트·스플라인 에디터, 맵 전체 불러오기

## 가볍게 한 것

- 처음 설정: Vanilla+ 화면, 시야 600 m, 작은 미러와 그림자, MSAA·SSAO·안개 끔, AI 차 60 %, AI 버스 10대, 사람 60명, 승객 절반, 시뮬레이션을 별도 스레드로. 이미 더 가볍게 해 둔 값은 그대로 둡니다.
- 전용 메모리가 있는 그래픽카드에서는 텍스처를 늘 압축한 채로 둡니다.
- 메모리가 10초 넘게 모자라면 보이는 거리를 300 m까지 단계적으로 줄이고 화면에 알려 줍니다.

## 그대로인 것

HTML 행선판·단말기, 단말기에서 정류장 넘기기, 앞뒤차 표시, 카드 태그 자세, 종이승차권·모바일 승차권, 한글 입력과 한글 정류장명은 K-OMSI와 같습니다.

**라이선스: GNU AGPL v3 (`AGPL-3.0-only`)**
