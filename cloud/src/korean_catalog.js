// Mirror of Android KoreanServices.entries and KoreanWorkflows.portals.
// Public entry points only. Skill documentation is not an official service endpoint.
export const KOREAN_CATALOG=[
  {
    "id": "kakao-place",
    "title": "������������ �� ������ ������",
    "portals": [
      {
        "label": "������������ �� ������ ������",
        "url": "https://map.kakao.com/"
      }
    ]
  },
  {
    "id": "naver-news",
    "title": "��������� �� ������ ������",
    "portals": [
      {
        "label": "��������� �� ������ ������",
        "url": "https://news.naver.com/"
      }
    ]
  },
  {
    "id": "coupang",
    "title": "������ �� ������ ������",
    "portals": [
      {
        "label": "������ �� ������ ������",
        "url": "https://www.coupang.com/"
      }
    ]
  },
  {
    "id": "danawa",
    "title": "��������� �� ������ ������",
    "portals": [
      {
        "label": "��������� �� ������ ������",
        "url": "https://search.danawa.com/"
      }
    ]
  },
  {
    "id": "gov",
    "title": "������24 �� �����������������",
    "portals": [
      {
        "label": "������24 �� �����������������",
        "url": "https://www.gov.kr/"
      }
    ]
  },
  {
    "id": "welfare",
    "title": "��������� �� �����������������",
    "portals": [
      {
        "label": "��������� �� �����������������",
        "url": "https://www.bokjiro.go.kr/"
      }
    ]
  },
  {
    "id": "notice",
    "title": "������������ �� ������ ������",
    "portals": [
      {
        "label": "������������ �� ������ ������",
        "url": "https://www.ips.go.kr/"
      }
    ]
  },
  {
    "id": "petition",
    "title": "��������������� �� ��������������",
    "portals": [
      {
        "label": "��������������� �� ��������������",
        "url": "https://www.epeople.go.kr/"
      }
    ]
  },
  {
    "id": "law",
    "title": "������������������������",
    "portals": [
      {
        "label": "������������������������",
        "url": "https://law.go.kr/"
      }
    ]
  },
  {
    "id": "school",
    "title": "��������� �� �����������������",
    "portals": [
      {
        "label": "��������� �� �����������������",
        "url": "https://parents.neis.go.kr/"
      },
      {
        "label": "��������� ������ ���������������",
        "url": "https://open.neis.go.kr/"
      }
    ]
  },
  {
    "id": "employment",
    "title": "������24 �� �����������������������",
    "portals": [
      {
        "label": "������24 �� �����������������������",
        "url": "https://www.work24.go.kr/"
      }
    ]
  },
  {
    "id": "tax",
    "title": "��������� �� ������",
    "portals": [
      {
        "label": "��������� �� ������",
        "url": "https://www.hometax.go.kr/"
      }
    ]
  },
  {
    "id": "localtax",
    "title": "��������� �� ���������",
    "portals": [
      {
        "label": "��������� �� ���������",
        "url": "https://www.wetax.go.kr/"
      }
    ]
  },
  {
    "id": "health",
    "title": "������������ �� ��������������",
    "portals": [
      {
        "label": "������������ �� ��������������",
        "url": "https://www.nhis.or.kr/"
      }
    ]
  },
  {
    "id": "consumer",
    "title": "������������������ �� ��������������������",
    "portals": [
      {
        "label": "������������������ �� ��������������������",
        "url": "https://www.kca.go.kr/odr/pg/ma/cnsutInfo.do"
      }
    ]
  },
  {
    "id": "transit",
    "title": "������ �� �������������������������",
    "portals": [
      {
        "label": "������������������������������",
        "url": "https://main.kotsa.or.kr/portal/contents.do?menuCode=01080800"
      }
    ],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/korean-transit-route.md"
  },
  {
    "id": "housing",
    "title": "������ �� ��������������������������",
    "portals": [
      {
        "label": "LH ������������ ������",
        "url": "https://apply.lh.or.kr/lhapply/apply/wt/wrtanc/selectWrtancList.do?mi=1026"
      }
    ],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/lh-notice-search.md"
  },
  {
    "id": "food",
    "title": "��������� �� ��������������������",
    "portals": [
      {
        "label": "KAMIS ������������",
        "url": "https://www.kamis.or.kr/customer/price/agricultureRetail/catalogue.do"
      }
    ],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/kamis-food-price.md"
  },
  {
    "id": "weather",
    "title": "������ �� ������������",
    "portals": [
      {
        "label": "��������� ������������",
        "url": "https://www.weather.go.kr/w/index.do"
      },
      {
        "label": "���������������",
        "url": "https://www.airkorea.or.kr/web/dustForecast"
      }
    ],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/korea-weather.md"
  },
  {
    "id": "waste",
    "title": "������������ �� ���������������",
    "portals": [
      {
        "label": "������ ��������������� ������������",
        "url": "https://www.data.go.kr/data/15025450/standard.do"
      }
    ],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/household-waste-info.md"
  },
  {
    "id": "delivery",
    "title": "������ �� ������������",
    "portals": [],
    "reference": "https://github.com/NomaDamas/k-skill/blob/main/docs/features/delivery-tracking.md"
  }
];
export const KOREAN_SERVICE_IDS=KOREAN_CATALOG.map(s=>s.id);
export const KOREAN_PUBLIC_HOSTS=new Set(KOREAN_CATALOG.flatMap(s=>s.portals.map(p=>new URL(p.url).hostname)));
export function koreanPortal(id){const entry=KOREAN_CATALOG.find(s=>s.id===id);if(!entry)throw Error('Unknown Korean service');return 'Registered service entry points (discovery only, not live results): '+JSON.stringify(entry);}
