"""The dances that go into the app: which recording, from which beat, what kind of piece it is, and what is set by hand in it. `arms`
says on which beat which arm (left, right) comes to which picture, as in shapes.py; `-` is as it was danced."""
def D(name,start=0,kind='groove',**more): return dict(name=name.replace('FM_','FM_cAll_').replace('BM_','BM_cAll_'),**{'from':start,'beats':16,'kind':kind},**more)
SLOW=dict(bend=.40,flow=.6,rest=.8)
PLAN=[
 # Big: arms overhead, wide lines, turns.
 D('gWA_sFM_d25_mWA0_ch01',0,'big',arms='0 - - | 15 up:point hip'),
 D('gWA_sFM_d25_mWA0_ch01',16,'big',arms='0 - - | 12 side diag | 13 bent bent | 14 - - | 15 diag low'),
 D('gWA_sFM_d25_mWA0_ch01',32,'big',arms='0 - - | 6 side side | 7 side low | 8 - - | 12 high hip | 13 - -'),
 D('gWA_sFM_d25_mWA0_ch01',48,'big',arms='0 - - | 1 hip high | 2 - - | 7 hip side | 8 - - | 14 bent bent | 15 high hip'),
 D('gWA_sFM_d26_mWA0_ch08',27,'big',arms='0 - - | 3 bent high | 4 side bent | 5 - - | 8 side side | 9 - - | 14 bent bent | 15 hip high:point'),
 D('gJS_sFM_d01_mJS3_ch04',0,'big',arms='0 - - | 9 side low | 10 - - | 12 guard guard | 13 - - | 15 hip up:point'),
 D('gJS_sFM_d01_mJS3_ch04',32,'big',arms='0 - - | 2 up bent | 3 side hip | 4 - - | 15 high low'),
 D('gJS_sFM_d02_mJS3_ch04',0,'big',arms='0 - - | 3 bent high | 4 hip side | 5 - - | 12 guard guard | 13 - - | 15 hip high:two'),
 D('gLO_sFM_d15_mLO2_ch17',32,'big',arms='0 - - | 13 frame frame | 14 - - | 15 high high'),
 D('gLO_sFM_d14_mLO2_ch10',0,'big'),
 D('gMH_sFM_d22_mMH3_ch04',0,'big',arms='0 side side | 1 diag low | 2 - - | 6 guard front | 7 - - | 14 high high | 15 side side'),
 D('gMH_sFM_d22_mMH3_ch04',36,'big',arms='0 - - | 1 side low | 2 - - | 5 low side | 6 - - | 14 bent bent | 15 high:point hip'),
 D('gKR_sFM_d29_mKR2_ch10',20,'big',arms='0 - - | 3 bent side | 4 - - | 15 hip v'),
 D('gLH_sFM_d16_mLH4_ch05',0,'big',arms='0 - - | 15 v hip'),
 # Big ones whose arms are set over steps that were danced.
 D('gLH_sBM_d18_mLH4_ch03',0,'big',arms='0 high:point hip | 1 bent bent | 2 hip high:point | 3 bent bent | 4 diag diag | 5 bent bent | 6 up up | 7 side side | 8 bent high:point | 9 bent bent | 10 high:point bent | 11 bent bent | 12 frame frame | 13 up:fist up:fist | 14 bent bent | 15 v hip'),
 D('gLH_sBM_d17_mLH4_ch02',0,'big',arms='0 side side | 1 bent bent | 2 diag low | 3 low diag | 4 bent bent | 5 ring ring | 6 side side | 7 hip hip | 8 side side | 9 bent bent | 10 low diag | 11 diag low | 12 bent bent | 13 in in | 14 off off | 15 up side'),
 D('gBR_sBM_d06_mBR2_ch01',0,'big',arms='0 side hip | 1 hip side | 2 side hip | 3 hip side | 4 pump pump | 5 bent bent | 6 diag diag | 7 up up | 8 front bent | 9 bent front | 10 front bent | 11 bent front | 12 frame frame | 13 side side | 14 hip hip | 15 up:point hip'),
 D('gBR_sBM_d04_mBR0_ch01',0,'big',arms='0 diag diag | 1 frame frame | 2 diag diag | 3 frame frame | 4 up side | 5 frame frame | 6 side up | 7 ring ring | 8 out out | 9 hip hip | 10 out out | 11 hip hip | 12 in in | 13 off off | 14 bent bent | 15 high:two hip'),
 D('gJS_sBM_d03_mJS3_ch06',0,'big',arms='0 diag low | 1 low diag | 2 bent bent | 3 ring ring | 4 side side | 5 bent bent | 6 side side | 7 hip hip | 8 low diag | 9 diag low | 10 bent bent | 11 ring ring | 12 guard guard | 13 bent bent | 14 frame frame | 15 high high'),
 # Grooves.
 D('gBR_sBM_d05_mBR4_ch01',0,arms='0 pump bent | 1 bent pump | 2 pump bent | 3 bent pump | 4 side bent | 5 bent side | 6 frame frame | 7 high high | 8 front bent | 9 bent bent | 10 bent front | 11 bent bent | 12 side low | 13 low side | 14 bent bent | 15 high:point hip'),
 D('gWA_sBM_d26_mWA4_ch02',0),
 D('gBR_sBM_d04_mBR1_ch01',0,arms='0 - - | 9 bent bent | 10 - - | 13 frame hip | 14 - -'),
 D('gWA_sBM_d25_mWA1_ch02',0,arms='0 - - | 15 hip up'),
 D('gJB_sBM_d08_mJB5_ch04',0),
 D('gLH_sFM_d16_mLH4_ch05',14,arms='0 - - | 3 bent bent | 4 - - | 15 low diag:point'),
 # Fast songs, danced at half their beat: steps and arms go on every half one.
 D('gHO_sFM_d19_mHO5_ch06',36,'fast',tempo=105,arms='0 - - | 15 hip high'),
 D('gBR_sBM_d05_mBR5_ch02',0,'fast',tempo=105,arms='0 - - | 15 low diag:point'),
 D('gHO_sBM_d20_mHO5_ch07',0,'fast',tempo=105,half=True,arms='0 pump bent | .5 bent pump | 1 pump bent | 1.5 bent pump | 2 side side | 3 bent bent | 3.5 up up | 4 bent pump | 4.5 pump bent | 5 bent pump | 5.5 pump bent | 6 side side | 6.5 bent bent | 7 high:point hip | 8 side bent | 8.5 bent bent | 9 bent side | 9.5 bent bent | 10 side bent | 10.5 bent bent | 11 up up | 12 bent bent | 12.5 side side | 13 bent bent | 13.5 side side | 14 bent bent | 15 hip high:two'),
 D('gHO_sBM_d21_mHO3_ch01',0,'fast',tempo=100,half=True,arms='0 diag low | .5 low diag | 1 diag low | 1.5 low diag | 2 bent bent | 2.5 up up | 3 side side | 4 low diag | 4.5 diag low | 5 low diag | 5.5 diag low | 6 bent bent | 6.5 up:fist up:fist | 7 flex flex | 8 front bent | 8.5 bent front | 9 front bent | 9.5 bent front | 10 bent bent | 11 high high | 12 bent front | 12.5 front bent | 13 bent bent | 13.5 up up | 14 bent bent | 15 diag:point low'),
 D('gMH_sBM_d23_mMH4_ch01',0,'fast',tempo=100,half=True,arms='0 in in | .5 off off | 1 in in | 1.5 off off | 2 bent bent | 3 side side | 4 in in | 4.5 off off | 5 in in | 5.5 off off | 6 bent bent | 7 up hip | 8 pump bent | 8.5 bent bent | 9 bent pump | 9.5 bent bent | 10 pump pump | 10.5 bent bent | 11 pump pump | 12 side bent | 12.5 bent side | 13 side bent | 13.5 bent side | 14 bent bent | 15 v hip'),
 # Quiet: somebody who sings to people.
 D('gLH_sBM_d17_mLH4_ch10',0,'quiet',tempo=90,arms='0 heart low | 4 out~ low | 7 out heart~ | 10 heart~ heart | 12 heart reach~ | 15 low~ diag~',**SLOW),
 D('gWA_sBM_d26_mWA0_ch08',0,'quiet',arms='0 clasp clasp | 4 out~ out~ | 7 clasp~ clasp~ | 8 clasp clasp | 11 high~ heart~ | 13 high heart | 15 side~ heart',**SLOW),
 D('gLO_sBM_d13_mLO2_ch05',0,'quiet',tempo=90,arms='0 hip low | 3 hip out~ | 5 hip out | 7 hip heart~ | 8 hip heart | 11 out~ heart | 13 diag~ heart | 15 low~ out~',**SLOW),
 D('gLH_sBM_d17_mLH4_ch08',0,'quiet',tempo=90,arms='0 low ear | 3 out~ ear | 6 heart~ ear | 8 heart low~ | 11 heart diag~ | 13 heart heart~ | 15 out~ out~',**SLOW),
]
