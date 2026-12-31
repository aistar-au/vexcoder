# Wattle 1 readback

Only the complete four-tool profile contributes to the table. Each row covers the records received on the workstation. Earlier sessions and hardware changes have separate rows. Left counts assignments without a verified receipt here. The original manifest identifies the local recording. The public archive carries the original manifest, a summary receipt and the evidence selected by the supplied packer. Tool schemas are checked against `4ccc8401`. A force flag records the launcher's selection. It cannot establish the unmodified client's behavior.

| Round | Host | GPU layers | Exact | Test passes, not exact | Failed | Refused by the client | Not graded | Left |
|---|---|---|---|---|---|---|---|---|
| 1 · 6 old profile | Windows | 0/49 | 2 | 0 | 1 | 1 | 2 | 2 |
| 1 · 5 old profile | Colab | 49/49 | 3 | 0 | 0 | 1 | 1 | 11 |
| 1 · 1 old profile | Debian | 0/49 | 1 | 0 | 0 | 0 | 0 | 7 |
| 1 · 1 old profile | ASRock | 0/49 | 1 | 0 | 0 | 0 | 0 | 7 |
| 2 · 7 old profile | Windows-PowerShell | 16/49 | 3 | 0 | 3 | 1 | 0 | 1 |
| 2 · 6 old profile, 2 corrected profile | Debian-CUDA | 14/49 | 3 | 0 | 4 | 0 | 1 | 0 |
| 2 · 5 old profile, 2 corrected profile | ASRock | 0/49 | 4 | 0 | 2 | 0 | 1 | 1 |
| 2 · 5 old profile | Colab-T4 | 49/49 | 3 | 0 | 0 | 1 | 1 | 11 |
| 2 · 3 old profile | Windows-GPU | 16/49 | 3 | 0 | 0 | 0 | 0 | 5 |
| 2 · 1 old profile | Windows-CPU | 0/49 | 1 | 0 | 0 | 0 | 0 | 7 |
| 3 · 8 corrected profile | Windows-PowerShell | 16/49 | 4 | 1 | 3 | 0 | 0 | 0 |
| d6c71185 · 1 corrected profile | Windows-PowerShell | 16/49 | 1 | 0 | 0 | 0 | 0 | 0 |
| d6c71185 · 1 corrected profile | Debian-CUDA | 14/49 | 1 | 0 | 0 | 0 | 0 | 0 |
| 4ccc8401 · 5 corrected profile | Debian-CUDA | 14/49 | 1 | 0 | 4 | 0 | 0 | 0 |
| 4ccc8401 · 5 corrected profile | ASRock | 0/49 | 1 | 0 | 4 | 0 | 0 | 0 |
| 31424a41 · 4 corrected profile | Windows-PowerShell | 16/49 | 0 | 0 | 2 | 0 | 2 | 4 |
| 31424a41 · 1 corrected profile | ASRock | 0/49 | 0 | 0 | 1 | 0 | 0 | 7 |
| 31424a41 · 1 corrected profile | Colab-T4 | 49/49 | 0 | 0 | 1 | 0 | 0 | 0 |
| 02e25379 · 4 corrected profile | Windows-PowerShell | 16/49 | 0 | 1 | 3 | 0 | 0 | 4 |
| 02e25379 · 2 corrected profile | Debian-CUDA | 14/49 | 0 | 0 | 2 | 0 | 0 | 6 |
| 02e25379 · 2 corrected profile | ASRock | 0/49 | 0 | 0 | 2 | 0 | 0 | 6 |
| 02e25379 · 8 corrected profile | Colab-T4 | 49/49 | 0 | 1 | 7 | 0 | 0 | 0 |
| f2b62b6f · 1 corrected profile | Windows-PowerShell | 16/49 | 0 | 0 | 1 | 0 | 0 | 0 |
| f2b62b6f · 1 corrected profile | Debian-CUDA | 14/49 | 0 | 0 | 1 | 0 | 0 | 0 |
| c3bfc342 · 8 corrected profile | Windows-PowerShell | 16/49 | 6 | 1 | 1 | 0 | 0 | 0 |

## T4 side comparisons

These are separate GPU observations. The grade describes the file and the final column records how the client ended the task. Neither test-only pass was exact.

| Model and window/output | Task | API | Value | Build | Grade | Client end |
|---|---|---|---:|---|---|---|
| 3-bit · 4096/512 | carriage-find | Messages | 901 | 02e25379 | test passes, not exact | completed |
| 3-bit · 4096/512 | carriage-find | Chat | 902 | 02e25379 | failed | failed |
| 3-bit · 4096/512 | range-find | Messages | 901 | 02e25379 | failed | failed |
| 3-bit · 4096/512 | range-find | Chat | 902 | 02e25379 | failed | failed |
| 3-bit · 4096/512 | last_line-find | Messages | 901 | 02e25379 | ungraded | partial, no manifest |
| 2-bit · 8192/1024 | carriage-find | Messages | 901 | f2b62b6f | test passes, not exact | failed |
| 2-bit · 8192/1024 | carriage-find | Chat | 902 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | range-find | Messages | 901 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | range-find | Chat | 902 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | last_line-find | Messages | 901 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | last_line-find | Chat | 902 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | boundary-find | Messages | 901 | f2b62b6f | failed | failed |
| 2-bit · 8192/1024 | boundary-find | Chat | 902 | f2b62b6f | failed | failed |

## Final T4 queue

Supporting GPU observations for the 3-bit file at 4,096/512, one slot, all 49 layers. The client was `13c06871` with the mutating override off. Token totals include cached input. A limit reached during a reply counts as a failure. Each archive digest and all files listed by its manifest verified on the Mac.

| Test | API | Value | Build | Grade | Outcome | Requests | Tokens | Manifest SHA-256 |
|---|---|---:|---|---|---|---:|---:|---|
| last_line-find | Chat | 906 | 13c06871 | failed | wrong change | 65 | 181,536 | `0ebb2ca20d7c25775162dfbbff98cc5a687a646f72a6f2816bab4431bbf5ff7a` |
| last_line-find | Messages | 905 | 13c06871 | failed | token_limit | 72 | 202,537 | `ad154389209a7e946915058afd38814083b3c97ba332e4756cdb344894ba0f03` |
| carriage-find | Chat | 906 | 13c06871 | failed | file unchanged | 38 | 102,487 | `509c202f80bdfa99ab63f359e004cdc5e8237bb3ea864f7589515ac4ff59cfb4` |
| carriage-find | Messages | 905 | 13c06871 | failed | file unchanged | 31 | 82,132 | `3f06079df447862be640ab39eb01533f14aa0d203f4b07b55229ab186e97d38d` |
| range-find | Chat | 906 | 13c06871 | failed | file unchanged | 65 | 181,562 | `2db0281eaf447b896a02081a827824692ee23d01dc8be55c754640049564ec34` |
| range-find | Messages | 905 | 13c06871 | failed | file unchanged | 65 | 180,083 | `95dccb6cb949be4a4214efa1bdf79d3b960a6b0ae3f1e7825b8c549674e712a1` |
| boundary-find | Chat | 906 | 13c06871 | failed | token_limit | 69 | 200,264 | `0678be702b79dbc766702744001eb70a8c1aff9f5e72c392ad3ed46dfb724fb8` |
| boundary-find | Messages | 905 | 13c06871 | failed | token_limit | 72 | 201,695 | `bcdb8a486e9435df0d399f261ba4a0cf1f95664abc5d4ab6a0c3f6cfd6d9faff` |

## M4 smoke, not in the score

The first seven runs used 38c697a0, Metal 41/41, one slot and 4096/512. All 47 dispatched calls had results. The first seven used the text-only server setting. Later runs used server parsing. In range-given Messages 907 replies 5 and 9 the outer JSON decoded, but the argument strings held literal line breaks. Both arguments failed independent JSON decoding. The client rejected both. The server supplied no native call there. Last_line Messages stopped in a written patch at the output limit. This group contributes no acceptance scores.

| Host | Commit | Case | API | Value | Window | Cache | End | Client observation | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 918 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 3547b9a386881e9817482f90 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 918 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run bdcce1039d4310c8c1e222c6 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 918 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 8a9c6b72f94653eaec40f6e1 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 918 | 4096 | cold | failed | 4 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 260bc606f4c5a28f2b85ddf7 --> |
| M4 smoke, not in the score | 38c697a0 | carriage-given | Chat | 908 | 4096 | cold | failed | 3 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 91e2a9c38d15d489c9926ff7 --> |
| M4 smoke, not in the score | 38c697a0 | carriage-given | Messages | 907 | 4096 | cold | failed | 2 calls, 0 without a result · runtime_error | — | 4 | no <!-- run 2dfad048992fc74052bcfcf4 --> |
| M4 smoke, not in the score | 38c697a0 | last_line-given | Chat | 908 | 4096 | cold | failed | 12 calls, 0 without a result · runtime_error | — | 12 | no <!-- run ea28981610b005b490d24d73 --> |
| M4 smoke, not in the score | 38c697a0 | last_line-given | Messages | 907 | 4096 | cold | failed | 1 calls, 0 without a result · runtime_error | — | 2 | no <!-- run 79d45f2cf345539c89473a07 --> |
| M4 smoke, not in the score | 38c697a0 | One rename | Messages | 909 | 4096 | cold | completed | 12 calls, 0 without a result | — | 12 | no <!-- run da920f22205a58ccabf41ce5 --> |
| M4 smoke, not in the score | 38c697a0 | range-given | Chat | 908 | 4096 | cold | failed | 10 calls, 0 without a result · compile_error | — | 10 | no <!-- run 5d2b8a6a5a00e31d51ee7f94 --> |
| M4 smoke, not in the score | 38c697a0 | range-given | Messages | 907 | 4096 | cold | failed | 7 calls, 0 without a result · runtime_error | — | 9 | no <!-- run b946af7bbdb9c616c5b97d0f --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9102 | 4096 | cold | failed | 13 calls, 0 without a result · verification_failed | — | 12 | no <!-- run b5f57bb16dff9bd95d553446 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9104 | 4096 | cold | failed | 11 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 9f2e2cb0a8c3718d3f35bd07 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9106 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 13 | no <!-- run de59d894008da6e9baf73e98 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9108 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 13 | no <!-- run 8df62c69ce2b680bdb398c6e --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9110 | 4096 | cold | failed | 13 calls, 0 without a result · verification_failed | — | 12 | no <!-- run 094676b4dabd470e4e882105 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9112 | 4096 | cold | failed | 22 calls, 0 without a result · does_not_compile | — | 23 | no <!-- run 5489651acf1595f0dee6cbd0 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Chat | 9114 | 4096 | cold | failed | 13 calls, 0 without a result · verification_failed | — | 12 | no <!-- run 437be2301e2cd7c0cff1c859 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9101 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 13 | no <!-- run 7d848e8f3c4565e16e771f28 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9103 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 14 | no <!-- run 59b489b7f5185662adc46606 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9105 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run f6896d0074c658399ea70ae9 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9107 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run e438fafb178c5320ed00cc46 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9109 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 47dff689e609389e1bbf7edd --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9111 | 4096 | cold | failed | 17 calls, 0 without a result · verification_failed | — | 19 | no <!-- run 26460428ee86503f6124ba99 --> |
| M4 smoke, not in the score | 7ac82a36 | One rename | Messages | 9113 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 8 | no <!-- run 71de667ceb4bd2408475eebd --> |
| M4 smoke, not in the score | 38c697a0 | carriage-given | Chat | 911 | 4096 | cold | failed | 3 calls, 0 without a result · server parsing · compile_error | — | 5 | no <!-- run b7626e1729b00d651b44361a --> |
| M4 smoke, not in the score | 38c697a0 | carriage-given | Messages | 910 | 4096 | cold | failed | 7 calls, 0 without a result · server parsing · compile_error | — | 12 | no <!-- run 0916671c2b1e0eabcf703b0e --> |
| M4 smoke, not in the score | 38c697a0 | last_line-given | Chat | 911 | 4096 | cold | failed | 6 calls, 0 without a result · server parsing · verification_failed | — | 8 | no <!-- run 8a3512158522b9fcfb5b5f03 --> |
| M4 smoke, not in the score | 38c697a0 | last_line-given | Messages | 910 | 4096 | cold | failed | 6 calls, 0 without a result · server parsing · compile_error | — | 6 | no <!-- run 1f194bde94e711a1ce48ab2b --> |
| M4 smoke, not in the score | 38c697a0 | range-given | Chat | 911 | 4096 | cold | failed | 13 calls, 0 without a result · server parsing · runtime_error | — | 15 | no <!-- run 7a9a2d46118298189b8e1a33 --> |
| M4 smoke, not in the score | 38c697a0 | range-given | Messages | 910 | 4096 | cold | failed | 9 calls, 0 without a result · server parsing · runtime_error | — | 9 | no <!-- run 6fd6902a8443d679cbe04387 --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Chat | 4102 | 4096 | cold | failed | 10 calls, 0 without a result · verification_failed | — | 10 | no <!-- run e1b8a4f71e4fed0ab02616e1 --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Chat | 4104 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 6eb4fec3516803b2eba004fd --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4101 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 1577f27ec063dbbe7fecc8fd --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4103 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 13 | no <!-- run ffb45720ff1e7822133d7bcf --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4105 | 4096 | cold | failed | 10 calls, 0 without a result · verification_failed | — | 10 | no <!-- run ef9781f4367f544b2be7616c --> |
| M4 smoke, not in the score | 3ea221de | One rename | Chat | 911 | 4096 | cold | failed | 15 calls, 0 without a result · server parsing · verification_failed | — | 13 | no <!-- run c44d80d3721b633e3e0ef436 --> |
| M4 smoke, not in the score | 3ea221de | One rename | Messages | 912 | 4096 | cold | failed | 16 calls, 0 without a result · server parsing · verification_failed | — | 14 | no <!-- run 71e6656fcd0a44c18242c63d --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 918 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run cc8c92ac8a198cd08cea7b43 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 918 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 8e65d50bbb91dc07651030ca --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 918 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 91270219aef355b6ea03c092 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 918 | 4096 | cold | failed | 4 calls, 0 without a result · verification_failed | — | 8 | no <!-- run ce07ccf9e68629b945fb6562 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6108 | 4096 | cold | completed | 3 calls, 0 without a result · test passes, not exact | — | 4 | no <!-- run bd21f4915d03966d3de63ca0 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6116 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 37477bed8c1086ef8dff3052 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6124 | 4096 | cold | failed | 7 calls, 0 without a result · runtime_error | — | 7 | no <!-- run e2a974aa04815f13ba2e011d --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6132 | 4096 | cold | completed | 5 calls, 0 without a result | — | 7 | no <!-- run d710ca0073f914fa2cab783d --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6140 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 8 | no <!-- run eca13fc63d85e2330d6ae94f --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6148 | 4096 | cold | completed | 9 calls, 0 without a result · test passes, not exact | — | 13 | no <!-- run afc4cb851ab0e4ec708686d4 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6156 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 70de2c201a35ff17f66c9fd0 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6164 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 18f7e8ac246818a9bc76a63c --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6172 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 44304ca35392efedbc6de93b --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6180 | 4096 | cold | completed | 5 calls, 0 without a result · test passes, not exact | — | 7 | no <!-- run cd7bce0a6e9eeb75f702c076 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6188 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run d90be4b1ca386c4cc12d2ee0 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6196 | 4096 | cold | failed | 19 calls, 0 without a result · does_not_compile | — | 21 | no <!-- run 40f7e265b7d465557c0842cf --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6204 | 4096 | cold | failed | 21 calls, 0 without a result · runtime_error | — | 21 | no <!-- run ed8baa65ae0ac478016f0f77 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6212 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run f6d23587eaf8bb271bf448fe --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6220 | 4096 | cold | completed | 3 calls, 0 without a result · test passes, not exact | — | 4 | no <!-- run 78cb18c88f1b9bdd686f1e74 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6228 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 5cf5559dd34a271f0cb6aa62 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6236 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 84ecce3471c793e2737f5f84 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 6244 | 4096 | cold | completed | 9 calls, 0 without a result · test passes, not exact | — | 13 | no <!-- run 8bd332709642945166b46033 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6104 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run e229575f202f02999253ceab --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6112 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 9bc077a56891c8336a196670 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6120 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 29d67a6670588f03eadb70bc --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6128 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 38019e8e16c7a6aeab52a7a3 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6136 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 277647a9fc6d68045bee2587 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6144 | 4096 | cold | completed | 5 calls, 0 without a result · test passes, not exact | — | 6 | no <!-- run 534f51dd5ad007c3945a8e06 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6152 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run de95aaf480d0219273035301 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6160 | 4096 | cold | failed | 13 calls, 0 without a result · verification_failed | — | 14 | no <!-- run a203d4003f778f8a358cd069 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6168 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 784af76c1e4b96eea9600553 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6176 | 4096 | cold | completed | 8 calls, 0 without a result · test passes, not exact | — | 11 | no <!-- run 90054019ae3e7eeb3aa25dcd --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6184 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run 20fc701062fa63f601815438 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6192 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run c50827832b49f5989345521b --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6200 | 4096 | cold | completed | 3 calls, 0 without a result · test passes, not exact | — | 4 | no <!-- run 6c3b13129b94300dbedf93ba --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6208 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run 34af4040a0bc721f7fb69548 --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6216 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run cd5250bab6d61b7ffce0532c --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6224 | 4096 | cold | completed | 6 calls, 0 without a result · test passes, not exact | — | 9 | no <!-- run ff7fc22abff7304eb067476c --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6232 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run cd2b5029b8e9fe7131b2eb0f --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6240 | 4096 | cold | completed | 7 calls, 0 without a result · test passes, not exact | — | 10 | no <!-- run d773f7178b5fa82a2c28595f --> |
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 6248 | 4096 | cold | completed | 2 calls, 0 without a result · test passes, not exact | — | 3 | no <!-- run bb604ba3633ae878e5254062 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6103 | 4096 | cold | failed | 23 calls, 0 without a result · does_not_compile | — | 23 | no <!-- run 4d5f1556d2c5cd1348d1a204 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6111 | 4096 | cold | failed | 31 calls, 0 without a result · does_not_compile | — | 34 | no <!-- run 4aea6b5b4565730544865029 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6119 | 4096 | cold | failed | 7 calls, 0 without a result · does_not_compile | — | 7 | no <!-- run 51ad85420e3d54a906424513 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6127 | 4096 | cold | failed | 41 calls, 0 without a result · does_not_compile | — | 45 | no <!-- run 9742f0579d69e595ea898768 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6135 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 1825f308f73bc52f63bad60b --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6143 | 4096 | cold | failed | 15 calls, 0 without a result · runtime_error | — | 15 | no <!-- run b3097920ce3f8a5ad4c1f723 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6151 | 4096 | cold | failed | 5 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 9534638d0cce3a943fb441ac --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6159 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 56d7f8dc3a1fb4764e955a47 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6167 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run 3e7e3b615f33e93781af6adc --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6175 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 1ebbee5c19d3ed6d3371b2cb --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6183 | 4096 | cold | failed | 28 calls, 0 without a result · does_not_compile | — | 28 | no <!-- run f76287d54ec776822b376db0 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6191 | 4096 | cold | failed | 5 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run b438fc0b771d2edc4b9111cb --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6199 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 9 | no <!-- run bf1e7121852942376047f86b --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6207 | 4096 | cold | failed | 10 calls, 0 without a result · runtime_error | — | 10 | no <!-- run 0f188ade9fb0f609e889c910 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6215 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 0bfc993a861907ffb14b7160 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6223 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run a8f1f0a34d4694aef20bc6d0 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6231 | 4096 | cold | failed | 9 calls, 0 without a result · does_not_compile | — | 13 | no <!-- run f4a09130020b38b84f7660f2 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6239 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run cb6f8e38b9f6fc4f29843a88 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 6247 | 4096 | cold | failed | 13 calls, 0 without a result · runtime_error | — | 15 | no <!-- run dda084999c2d422264311bc4 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6107 | 4096 | cold | failed | 17 calls, 0 without a result · runtime_error | — | 17 | no <!-- run a4b5cc9dcf7cd9691ed23bc6 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6115 | 4096 | cold | failed | 12 calls, 0 without a result · does_not_compile | — | 16 | no <!-- run 387ba8f9f81797ddb90cf68d --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6123 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run eeec003993e5865c48b4618e --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6131 | 4096 | cold | failed | 13 calls, 0 without a result · runtime_error | — | 15 | no <!-- run b35b63c282faaf95ff56063f --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6139 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 991304bfff99cc5c847052da --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6147 | 4096 | cold | failed | 5 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 216294b12c2158f70671fb7f --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6155 | 4096 | cold | failed | 10 calls, 0 without a result · runtime_error | — | 10 | no <!-- run 1a210a1489b4c76983f43a4b --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6163 | 4096 | cold | failed | 22 calls, 0 without a result · verification_failed | — | 22 | no <!-- run 94afeb674f67e1f3d262cfb1 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6171 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 11 | no <!-- run c684b7632d4b6fb137493915 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6179 | 4096 | cold | failed | 31 calls, 0 without a result · does_not_compile | — | 34 | no <!-- run aee5eafaaf3c09f2a95b6b7b --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6187 | 4096 | cold | failed | 15 calls, 0 without a result · does_not_compile | — | 20 | no <!-- run 33fa05c98c6926236ff8812e --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6195 | 4096 | cold | failed | 2 calls, 0 without a result · does_not_compile | — | 5 | no <!-- run fa65a7635042b4e8a885d42d --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6203 | 4096 | cold | failed | 22 calls, 0 without a result · does_not_compile | — | 24 | no <!-- run 50627e2ecf508a3eeb21f7e9 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6211 | 4096 | cold | failed | 20 calls, 0 without a result · does_not_compile | — | 23 | no <!-- run d91e74ca06c1b8dfb59b7cf7 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6219 | 4096 | cold | failed | 7 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run dd36bd1e3ee8d62b5372dce5 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6227 | 4096 | cold | failed | 10 calls, 0 without a result · does_not_compile | — | 11 | no <!-- run 2f53b31b07cd3624661fd9f3 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6235 | 4096 | cold | failed | 9 calls, 0 without a result · does_not_compile | — | 13 | no <!-- run edf3a3e7e0b270bd722ffbcb --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 6243 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 7e2810cd68ce84d8198ce37d --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6106 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run 4db31e53b286ae6db88d1d11 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6114 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 46cdf54cd28a533bb799f5b3 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6122 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 8 | no <!-- run c900360592ff568c45a99898 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6130 | 4096 | cold | completed | 2 calls, 0 without a result | — | 3 | no <!-- run 8080962abd9b508ebdb9b556 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6138 | 4096 | cold | failed | 9 calls, 0 without a result · does_not_compile | — | 11 | no <!-- run e411371deb5fcfcf0fd204c8 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6146 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 02bfea74ebc94a7d45ef6c5e --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6154 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run 0933d52ae8116938c2c35d04 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6162 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 8 | no <!-- run 6a0e265de9de7c36b3961f06 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6170 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 14 | no <!-- run 40ce93f26248eacdbf459276 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6178 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run a704e052ba4af7ac53287273 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6186 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run b8a4bdeac0713c36b9fcc58b --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6194 | 4096 | cold | failed | 27 calls, 0 without a result · verification_failed | — | 29 | no <!-- run a8f998b8299d63ff22841bae --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6202 | 4096 | cold | failed | 15 calls, 0 without a result · runtime_error | — | 15 | no <!-- run be79b5dbfd15640c522edb88 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6210 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 3141b9fe4d36fb49e027f8e8 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6218 | 4096 | cold | failed | 11 calls, 0 without a result · does_not_compile | — | 13 | no <!-- run 3fae7ceb28a9dc22d4de5177 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6226 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run b4041cb23666e223d4911316 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6234 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run 2e7efc44e9f051cd70875858 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 6242 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 4df2fc87ddee3c03555d1d1b --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6102 | 4096 | cold | failed | 18 calls, 0 without a result · runtime_error | — | 19 | no <!-- run 05d608c3a42ca953c8e9ed30 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6110 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run d69bcdfc962914cb866ae222 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6118 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 1b6b55de624dadbacdbc3267 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6126 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 6 | no <!-- run 500a51dfbd1acb283e56db00 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6134 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run b8c714ed2569fb867e808182 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6142 | 4096 | cold | failed | 7 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run 4993659f28bbfa6b3f4430ed --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6150 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 6 | no <!-- run 874016f9e2bf04f0076d9efa --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6158 | 4096 | cold | failed | 4 calls, 0 without a result · verification_failed | — | 9 | no <!-- run 67451c3d52ad323e2c89d9b5 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6166 | 4096 | cold | failed | 9 calls, 0 without a result · does_not_compile | — | 12 | no <!-- run 153d24fe4f3678c0ab255e06 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6174 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 8 | no <!-- run 04cb53e6376273dac3c444a9 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6182 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 108356b1a9b3b4c7525e374c --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6190 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run ce9d9e29a70cff473cfc169c --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6198 | 4096 | cold | failed | 6 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run 27105efc66ce53bd78c2e782 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6206 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run b6c4fedabb7483ea452b8ffd --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6214 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 9 | no <!-- run f91784b4cf19890f38040617 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6222 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 13 | no <!-- run 7931ea93893a1a48ff2ad8bb --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6230 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 4c062c9194c60932018891cd --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6238 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run c47005a782103ca856422459 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 6246 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 04b4dda92a37b19f33798ec6 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6101 | 4096 | cold | failed | 12 calls, 0 without a result · runtime_error | — | 14 | no <!-- run affaf04d3b0c9f2bb17d193c --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6109 | 4096 | cold | failed | 2 calls, 0 without a result · verification_failed | — | 5 | no <!-- run 5276b74189cd07566418f177 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6117 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 6 | no <!-- run 2debeeca1ae4efae02d61a5b --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6125 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 2ba9d96a82e75db81b9c21bc --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6133 | 4096 | cold | failed | 21 calls, 0 without a result · runtime_error | — | 23 | no <!-- run b06e936b9459d0a675e31d1c --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6141 | 4096 | cold | failed | 9 calls, 0 without a result · runtime_error | — | 9 | no <!-- run e0d4562cc7277b171fb659bd --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6149 | 4096 | cold | failed | 2 calls, 0 without a result · verification_failed | — | 5 | no <!-- run 1c43e985e4b5766e8e14c0aa --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6157 | 4096 | cold | failed | 7 calls, 0 without a result · verification_failed | — | 10 | no <!-- run ef69f95623c898f0f0a1cc3b --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6165 | 4096 | cold | failed | 13 calls, 0 without a result · verification_failed | — | 16 | no <!-- run 81ca18a4b42bc537390c2d81 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6173 | 4096 | cold | failed | 8 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run ced2315a5ad686cafbe85551 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6181 | 4096 | cold | failed | 7 calls, 0 without a result · runtime_error | — | 7 | no <!-- run 0990a5a7a6ea2cd6e7009921 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6189 | 4096 | cold | failed | 5 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 96e30c82ad3c85eaa1728ce1 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6197 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 8 | no <!-- run e35518391cf867da596f1a5e --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6205 | 4096 | cold | failed | 5 calls, 0 without a result · verification_failed | — | 7 | no <!-- run 791040c98837bb33b7317913 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6213 | 4096 | cold | failed | 17 calls, 0 without a result · does_not_compile | — | 17 | no <!-- run d57dcece621e9ecc94bb3d8c --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6221 | 4096 | cold | failed | 16 calls, 0 without a result · does_not_compile | — | 15 | no <!-- run f2ba535ef75066e29ad48a44 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6229 | 4096 | cold | failed | 9 calls, 0 without a result · runtime_error | — | 11 | no <!-- run da9705264a8bd6fcd03341f6 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6237 | 4096 | cold | failed | 10 calls, 0 without a result · does_not_compile | — | 10 | no <!-- run 6250605909b511955f6a70c4 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 6245 | 4096 | cold | failed | 19 calls, 0 without a result · runtime_error | — | 19 | no <!-- run 06dc71079c70b19787ef21bd --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6105 | 4096 | cold | completed | 3 calls, 0 without a result | — | 4 | no <!-- run 077fa0aeb75808cd2e359e7d --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6113 | 4096 | cold | failed | 7 calls, 0 without a result · runtime_error | — | 7 | no <!-- run f1d9c2f0ce771063be139b9c --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6121 | 4096 | cold | failed | 16 calls, 0 without a result · verification_failed | — | 20 | no <!-- run 940cf4e569880c3fbb7726c5 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6129 | 4096 | cold | failed | 14 calls, 0 without a result · runtime_error | — | 14 | no <!-- run e0a0840ca032edb10ee721bb --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6137 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 9 | no <!-- run addb68dca6faa7fa94371435 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6145 | 4096 | cold | failed | 8 calls, 0 without a result · runtime_error | — | 7 | no <!-- run bbc9dbeb9286ecd3cb8f6351 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6153 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run a8f3437343d307688b89f569 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6161 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 10 | no <!-- run e2c4b15f9ff61a642845f91a --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6169 | 4096 | cold | failed | 32 calls, 0 without a result · does_not_compile | — | 34 | no <!-- run a54fb1014fe2171383c946e8 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6177 | 4096 | cold | failed | 26 calls, 0 without a result · runtime_error | — | 25 | no <!-- run adb4cd65798066b7e95022e7 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6185 | 4096 | cold | failed | 9 calls, 0 without a result · runtime_error | — | 9 | no <!-- run eb3673966366580dfec1cc31 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6193 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 9 | no <!-- run d8ee88471e4def14961e9bda --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6201 | 4096 | cold | failed | 29 calls, 0 without a result · does_not_compile | — | 28 | no <!-- run 87418a28876122a8bf9ff5d6 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6209 | 4096 | cold | failed | 2 calls, 0 without a result · verification_failed | — | 5 | no <!-- run 09281ca11c017cb4b1558d8b --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6217 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run d5d7553ce8579f8d2e214c28 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6225 | 4096 | cold | failed | 2 calls, 0 without a result · verification_failed | — | 5 | no <!-- run 40448fdaaa066a1b53f91f8f --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6233 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run 048cddc25a138899d13acd14 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6241 | 4096 | cold | failed | 3 calls, 0 without a result · does_not_compile | — | 6 | no <!-- run f47be68718954d399a955934 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 6249 | 4096 | cold | failed | 32 calls, 0 without a result · does_not_compile | — | 32 | no <!-- run f13fa8e6a4f9ff82136e7d1d --> |
| M4 smoke, not in the score | 3ea221de | cut-call | Chat | 914 | 4096 | warm server | failed | cut_tool_call · 0 calls, 0 results | — | 2 | no |
| M4 smoke, not in the score | 3ea221de | cut-call | Messages | 914 | 4096 | warm server | failed | cut_tool_call · 0 calls, 0 results | — | 2 | no |
| M4 smoke, not in the score | 3ea221de | cut-text | Chat | 913 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 3ea221de | cut-text | Messages | 913 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 3ea221de | inside frame | Chat | 916 | 4096 | warm server | failed | incomplete_sse_frame · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 3ea221de | inside frame | Messages | 916 | 4096 | warm server | failed | incomplete_sse_frame · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 3ea221de | two-reads | Chat | 915 | 4096 | warm server | failed | incomplete_response · 2 calls, 2 results | — | 2 | no |
| M4 smoke, not in the score | 3ea221de | two-reads | Messages | 915 | 4096 | warm server | failed | incomplete_response · 2 calls, 2 results | — | 2 | no |
| M4 smoke, not in the score | 3ea221de | between frames | Chat | 917 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 3ea221de | between frames | Messages | 917 | 4096 | warm server | failed | incomplete_tool_arguments · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 9a77bab7 | between frames | Chat | 917 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no |
| M4 smoke, not in the score | 9a77bab7 | between frames | Messages | 917 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no |

Inside-frame and between-frame runs used controlled relay disconnects with a real server. The short text and call probes used 128 output tokens. The two-read probes returned both results and reached the output limit on the next reply. Each row reports the client outcome. Two relay captures (Messages 916 and Chat 917 on 3ea221de) recorded an early digest while the server was still writing. Their original digests and final readbacks are separate. Only the delivered prefix reached the client. These probes do not measure repair accuracy.


## Exceptions

| Host and round | Test | API | Value | Outcome | Client words | Edit IDs | Original manifest SHA-256 |
|---|---|---|---|---|---|---|---|
| ASRock R02e25379 · corrected profile | carriage-find | chat | 902 | failed · file unchanged · failed | — | No recorded write | `41845794a836c632db570415d16dd630345d497a5c71b9b1c3c8a52ffa02733c` |
| ASRock R02e25379 · corrected profile | carriage-find | messages | 901 | failed, does not compile | Hunk 1 does not fit src/tools/scan.rs: its old lines are not there one after the other. Its first line is at line 263. Line 266 is `let text = std::str::from_utf8(&bytes[first..end]).map_err(\|_\| Error::BadUtf8)?;`, but the hunk has `let text = std::str::from_utf8(&bytes[first..end])?;` there. Nothing was changed. apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_15_0001, task-edit/1/tx_17_0001, task-edit/1/tx_19_0001, task-edit/1/tx_20_0001 | `f87ecbea19488bf49da41c49ac9927c71eeef027b36f82c3ae9cd556b2b5f240` |
| ASRock R2 · corrected profile | boundary-find | messages | 901 | failed · file unchanged · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_16_0001, task-edit/1/tx_17_0001 | `6ace11ef18c8140e49e642d45da4130d54d4363d814f2c90eaddf8195ed998c6` |
| ASRock R2 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `44cf846f78f6ac79aa2823a77329b40779abc413b2f7446cb9c98115277d49aa` |
| ASRock R2 · old profile | carriage-find | messages | 901 | not graded | — | No recorded write | `48b391e45d4ed6888ed7094549698f1aaa8a0f52d981e53b7fbcdb5c808d5a1c` |
| ASRock R31424a41 · corrected profile | carriage-find | chat | 902 | failed · file unchanged · failed | — | No recorded write | `4b453fd55f39fdb9b56f883fa634b55f23a19dc38cd10b02b2b79fd271a7c311` |
| ASRock R4ccc8401 · corrected profile | boundary-find | messages | 901 | failed · file unchanged · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_16_0001, task-edit/1/tx_17_0001 | `1adb057fe85fe99652feb758b8f86bf58c762e2e0c05eda2692585b478cda59a` |
| ASRock R4ccc8401 · corrected profile | carriage-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `62fbc8c0c0da92bc1e5c0fc80001cdcf3854763f8e2b96f22ea740b294c59bae` |
| ASRock R4ccc8401 · corrected profile | last_line-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `702106068770dedbdc48a33a6cc18868cb12aec28e2fb6c5d1b7f92e3abc8ca4` |
| ASRock R4ccc8401 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `f5b7c1730627d358477b4bf864f03ca72b0b0a3be25c99d06fac16f204c9cb09` |
| Colab R1 · old profile | carriage-find | messages | 901 | not graded | — | No recorded write | `cc78da51fa2148384b9e22cdd630bb5000fa73f128cce633611a41b480fe603d` |
| Colab R1 · old profile | last_line-given | messages | 901 | refused by the client · file unchanged · failed | invalid_stop_sequence before the edit | task-edit/1/tx_3_0001, task-edit/1/tx_5_0001 | `39da2e5a2ff59f2e160c6d1798684ddb7dd43ca188a927a5d923d6fe23f83d11` |
| Colab-T4 R02e25379 · corrected profile | boundary-find | chat | 902 | failed · wrong change · failed | edit_file did not run: old_str and new_str are identical. Copy old_str from read_file and put only the replacement in new_str. | task-edit/1/tx_23_0001, task-edit/1/tx_30_0001, task-edit/1/tx_40_0001, task-edit/1/tx_43_0001, task-edit/1/tx_55_0001, task-edit/1/tx_60_0001, task-edit/1/tx_79_0001 | `4caae759c3bba42e3acce76d51cb90f0385a48c89eae268ed1bc310f35f5027e` |
| Colab-T4 R02e25379 · corrected profile | boundary-find | messages | 901 | failed · wrong change · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 110. Line 114 is `.map(\|(at, ch)\| at + ch.len_utf8())`, but the hunk has `.last()` there. Nothing was changed. Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 105. Line 114 is `.map(\|(at, ch)\| at + ch.len_utf8())`, but the hunk has `.last()` there. Nothing was changed. apply_patch did not run: supply exactly one of patch or content Tool round limit reached (64). No call ran. | task-edit/1/tx_22_0001, task-edit/1/tx_47_0001, task-edit/1/tx_53_0001, task-edit/1/tx_64_0001, task-edit/1/tx_66_0001, task-edit/1/tx_67_0001, task-edit/1/tx_70_0001, task-edit/1/tx_77_0001, task-edit/1/tx_79_0001, task-edit/1/tx_81_0001, task-edit/1/tx_83_0001, task-edit/1/tx_93_0001, task-edit/1/tx_108_0001, task-edit/1/tx_119_0001, task-edit/1/tx_133_0001, task-edit/1/tx_136_0001, task-edit/1/tx_138_0001, task-edit/1/tx_141_0001, task-edit/1/tx_145_0001, task-edit/1/tx_148_0001 | `a420c2889ee70853a9fa5599bd140ea263020814efa8a76e8dcbd94d55109077` |
| Colab-T4 R02e25379 · corrected profile | carriage-find | chat | 902 | failed, does not compile | — | task-edit/1/tx_32_0001 | `a2e8987ee725ac41d9afadc52e5b715257d959e7c43d955745e494c3042c82cb` |
| Colab-T4 R02e25379 · corrected profile | carriage-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `69c1c46916373c02a37fcd62778853b1a1b9b4abce586243f90b163d9f67d2b6` |
| Colab-T4 R02e25379 · corrected profile | last_line-find | chat | 902 | failed · file unchanged · failed | — | No recorded write | `ffb85b8d5e5e080dd3cc09c0614696ca5a0802fbc4ebf42d11a4bda2bcf8d62d` |
| Colab-T4 R02e25379 · corrected profile | last_line-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `e2ea156fe84309cc3faafba042a142409b452eaa95d072a05c192e6761aa7575` |
| Colab-T4 R02e25379 · corrected profile | range-find | chat | 902 | failed · file unchanged · failed | Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 26. Line 28 is `/// What a read returned. The text is part of the file, unchanged.`, but the hunk has `fn until(&self) -> usize {` there. Nothing was changed. | task-edit/1/tx_30_0001, task-edit/1/tx_34_0001, task-edit/1/tx_36_0001, task-edit/1/tx_39_0001, task-edit/1/tx_44_0001, task-edit/1/tx_46_0001, task-edit/1/tx_51_0001, task-edit/1/tx_54_0001, task-edit/1/tx_59_0001, task-edit/1/tx_61_0001 | `9932635d3d0efae3ee89b4b6208d6ba93d8dfac7caf3a18c00d34a2c47c09670` |
| Colab-T4 R2 · old profile | carriage-find | messages | 901 | not graded | — | No recorded write | `a064754b14be49b4a906d8edb294b55fc5fa564d6bf6b6c239c9f0c4b95b1239` |
| Colab-T4 R2 · old profile | last_line-given | messages | 901 | refused by the client · file unchanged · failed | invalid_stop_sequence before the edit | task-edit/1/tx_3_0001, task-edit/1/tx_5_0001 | `fcebdc2e466f352a477d4b733e5fc97c291639533436e053c4334822dc25b486` |
| Colab-T4 R31424a41 · corrected profile | carriage-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `8edab6ff2326062e724141d6040da7c81f815b32704d259e133c44775b56a5b8` |
| Debian-CUDA R02e25379 · corrected profile | range-find | chat | 902 | failed · wrong change · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_52_0001, task-edit/1/tx_58_0001, task-edit/1/tx_60_0001, task-edit/1/tx_61_0001 | `a8f939dcb940d524d3fae05f78e4b47178b56fe92b469a2319f263c9cf9f9646` |
| Debian-CUDA R02e25379 · corrected profile | range-find | messages | 901 | failed · wrong change · failed | Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Nothing was changed. apply_patch did not run: The patch has no line with "-" or "+", so it changes nothing. | task-edit/1/tx_26_0001, task-edit/1/tx_52_0001, task-edit/1/tx_54_0001, task-edit/1/tx_55_0001 | `5185417a24c74f7333730927c0a7936dc8800ec820a019f5cd437db82fa81d14` |
| Debian-CUDA R2 · corrected profile | last_line-find | messages | 901 | failed · file unchanged · failed | Read src/tools/pages.rs with read_file before editing. | task-edit/1/tx_28_0001, task-edit/1/tx_34_0001, task-edit/1/tx_36_0001, task-edit/1/tx_41_0001, task-edit/1/tx_43_0001 | `62a3982516b41c63a3d25c58e9be94d6bcb5e15eb5b0691273505299836c8ebc` |
| Debian-CUDA R2 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `48729398ef8677cfbb55f86d0a86d54f3b80e572514429ec62fb287e54a658c7` |
| Debian-CUDA R2 · old profile | boundary-find | messages | 901 | not graded | — | No recorded write | `f6cfba69e80f51f9f993d8b532a23ebffaba7a5eea44e4fe6c3afba9a960aa85` |
| Debian-CUDA R2 · old profile | carriage-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `a2216e3a0384b174d9bd4ad6c1d3abb8cc25f0644570081730764c9d6fb983d3` |
| Debian-CUDA R2 · old profile | last_line-given | messages | 901 | failed · file unchanged · failed | invalid_stop_sequence before the edit | No recorded write | `afc7a00c8ce4718a7857d0d9d3271dd0fa2b20ae5db0e2bc016e5f707f795b62` |
| Debian-CUDA R4ccc8401 · corrected profile | boundary-find | messages | 901 | failed, does not compile | apply_patch did not run: The patch has no line with "-" or "+", so it changes nothing. | task-edit/1/tx_17_0001, task-edit/1/tx_26_0001, task-edit/1/tx_32_0001, task-edit/1/tx_35_0001, task-edit/1/tx_38_0001, task-edit/1/tx_39_0001 | `05a3baca788a6f14b4f605bceb74e68e70ac1c6494bed752c218b46cfee6f028` |
| Debian-CUDA R4ccc8401 · corrected profile | carriage-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `c762208c6225f599e1df68134de0632d3d98bde5519f83cfa380b2ffd16957c8` |
| Debian-CUDA R4ccc8401 · corrected profile | last_line-find | messages | 901 | failed · file unchanged · failed | — | task-edit/1/tx_28_0001, task-edit/1/tx_35_0001 | `6489ec6cef89bbd038c0355ee89474ee1c340ff18a0f9920fe9ab68a7d8a45b3` |
| Debian-CUDA R4ccc8401 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | — | No recorded write | `20ba15df77eaa9356b8b7c7d5a457cd50c0da46a0b250c776854f0fb9e75fcff` |
| Debian-CUDA Rf2b62b6f · corrected profile | carriage-find | messages | 901 | failed · wrong change · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_8_0001, task-edit/1/tx_24_0001, task-edit/1/tx_26_0001, task-edit/1/tx_48_0001, task-edit/1/tx_52_0001, task-edit/1/tx_71_0001, task-edit/1/tx_74_0001, task-edit/1/tx_77_0001 | `06561641a0bfdee589506af99679c22aded3208c4f281c7269b85922c9e76ea1` |
| Windows R1 · old profile | boundary-given | messages | 901 | failed · file unchanged · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_2_0001, task-edit/1/tx_3_0001 | `a8bd3d2444603e2eb380c6e841dd55d82802f31ba75d5c36131a82888656b967` |
| Windows R1 · old profile | carriage-find | messages | 901 | not graded | — | No recorded write | `2cb51a3648b222e55360791b8915a487339b3a6f53c4c38ed23103507efba92c` |
| Windows R1 · old profile | last_line-given | messages | 901 | refused by the client · file unchanged · failed | Blocked mutating tool call `edit_file` because this request appears read-only. Use read-only tools (`read_file`, `search_files`, `list_files`, `list_dir`, `glob_files`, `git_status`, `git_diff`, `git_log`, `git_show`) and answer from those results. No file changes were made. Blocked mutating tool call `apply_patch` because this request appears read-only. Use read-only tools (`read_file`, `search_files`, `list_files`, `list_dir`, `glob_files`, `git_status`, `git_diff`, `git_log`, `git_show`) and answer from those results. No file changes were made. | task-edit/1/tx_2_0001, task-edit/1/tx_5_0001 | `5e1a7c4191df4919e4f2351065e2a031c9f9d33566f373adf2c4d4039e04e903` |
| Windows R1 · old profile | range-find | messages | 901 | not graded | — | No recorded write | `ae7c8334babe2d6d81f6f3096db34719cbdc8eb4f1d30286b4d2518b7bc4ed92` |
| Windows-PowerShell R02e25379 · corrected profile | carriage-find | chat | 902 | failed · file unchanged · failed | Hunk 1 does not fit src/tools/scan.rs: its old lines are not there one after the other. Its first line is at line 257. Line 261 is `first += 1;`, but the hunk has `while !letter(first) {` there. Nothing was changed. apply_patch did not run: Line 17 of the patch begins with neither a space, "-" nor "+": "}". Nothing was changed. apply_patch did not run: Line 21 of the patch begins with neither a space, "-" nor "+": "}". Nothing was changed. | task-edit/1/tx_18_0001, task-edit/1/tx_26_0001, task-edit/1/tx_28_0001, task-edit/1/tx_31_0001, task-edit/1/tx_36_0001 | `23fbd9ccf18207324f6afca16f549a47cc37e6346c01f573662ee71396ca2bbb` |
| Windows-PowerShell R02e25379 · corrected profile | range-find | chat | 902 | failed · wrong change · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". apply_patch did not run: The patch has no line with "-" or "+", so it changes nothing. edit_file did not run: old_str and new_str are identical. Copy old_str from read_file and put only the replacement in new_str. This change may already be in src/tools/pages.rs at line 181. Nothing changed. Check it with read_file offset=181, limit=1. If it is there, go to the next change. This change may already be in src/tools/pages.rs at line 86. Nothing changed. Check it with read_file offset=86, limit=1. If it is there, go to the next change. | task-edit/1/tx_16_0001, task-edit/1/tx_69_0001, task-edit/1/tx_79_0001, task-edit/1/tx_82_0001, task-edit/1/tx_86_0001, task-edit/1/tx_87_0001, task-edit/1/tx_97_0001, task-edit/1/tx_101_0001, task-edit/1/tx_105_0001, task-edit/1/tx_108_0001, task-edit/1/tx_114_0001, task-edit/1/tx_117_0001, task-edit/1/tx_122_0001, task-edit/1/tx_125_0001, task-edit/1/tx_127_0001, task-edit/1/tx_130_0001, task-edit/1/tx_133_0001, task-edit/1/tx_136_0001, task-edit/1/tx_138_0001, task-edit/1/tx_142_0001, task-edit/1/tx_146_0001, task-edit/1/tx_150_0001, task-edit/1/tx_155_0001, task-edit/1/tx_160_0001, task-edit/1/tx_172_0001, task-edit/1/tx_176_0001 | `49210fb7e93432551d7d2da057f7d1c54f03559364d487bda376364bbe8dfdb1` |
| Windows-PowerShell R02e25379 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | Tool round limit reached (64). No call ran. | task-edit/1/tx_65_0001 | `4970ff76511b40c62c1ff15a9ad4f55941b76fb46cf730a175698dfaf35fd144` |
| Windows-PowerShell R2 · old profile | boundary-find | messages | 901 | failed · file unchanged · failed | invalid_stop_sequence before the edit | No recorded write | `6aee82cbbf09aca7b61276ceb50dad04f1d62ae1181be9e78e76a9773711d2ff` |
| Windows-PowerShell R2 · old profile | carriage-find | messages | 901 | failed · file unchanged · failed | invalid_stop_sequence before the edit | No recorded write | `fb059b6eef54fa03c05817c6671e53fcc6c6890ba8d172031d941d0e30e2250b` |
| Windows-PowerShell R2 · old profile | last_line-given | messages | 901 | refused by the client · file unchanged · failed | Blocked mutating tool call `apply_patch` because this request appears read-only. Use read-only tools (`read_file`, `search_files`, `list_files`, `list_dir`, `glob_files`, `git_status`, `git_diff`, `git_log`, `git_show`) and answer from those results. No file changes were made. Blocked mutating tool call `edit_file` because this request appears read-only. Use read-only tools (`read_file`, `search_files`, `list_files`, `list_dir`, `glob_files`, `git_status`, `git_diff`, `git_log`, `git_show`) and answer from those results. No file changes were made. | task-edit/1/tx_3_0001, task-edit/1/tx_5_0001 | `11f60293e4549bc8a01d5a258f49775763446d1877e8caa6cab385b996dd2157` |
| Windows-PowerShell R2 · old profile | range-find | messages | 901 | failed · file unchanged · failed | Tool round limit reached (64). No call ran. | task-edit/1/tx_65_0001 | `bfa977419627e0c696664c0d62a20bebe27c7f626da2d48feddac63ff7f604f6` |
| Windows-PowerShell R3 · corrected profile | boundary-find | messages | 901 | failed · wrong change · failed | Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 115. Line 118 is `let left = self.room - self.chars;`, but the hunk has `let fits = line` there. Nothing was changed. Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 106. Line 111 is `let end_byte = part.chars().take(skipped).collect::<String>().len();`, but the hunk has `self.pass(&part[..skipped]);` there. Nothing was changed. Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 105. Line 111 is `let end_byte = part.chars().take(skipped).collect::<String>().len();`, but the hunk has `self.pass(&part[..skipped]);` there. Nothing was changed. apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". Tool round limit reached (64). No call ran. | task-edit/1/tx_14_0001, task-edit/1/tx_31_0001, task-edit/1/tx_33_0001, task-edit/1/tx_47_0001, task-edit/1/tx_67_0001, task-edit/1/tx_69_0001, task-edit/1/tx_88_0001, task-edit/1/tx_103_0001, task-edit/1/tx_106_0001, task-edit/1/tx_108_0001, task-edit/1/tx_111_0001, task-edit/1/tx_128_0001, task-edit/1/tx_134_0001, task-edit/1/tx_136_0001, task-edit/1/tx_138_0001, task-edit/1/tx_153_0001 | `a78db98f2cb9fbab315d9cbd1ef4bcf74038623209d912d342ff260044a27b68` |
| Windows-PowerShell R3 · corrected profile | last_line-find | messages | 901 | failed · wrong change · failed | apply_patch did not run: supply exactly one of patch or content apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_21_0001, task-edit/1/tx_27_0001, task-edit/1/tx_29_0001, task-edit/1/tx_37_0001 | `c379e44b13da759707ea56b9e78b8add85feaea379ffb489df03b04fcfca022f` |
| Windows-PowerShell R3 · corrected profile | range-find | messages | 901 | failed · file unchanged · failed | Tool round limit reached (64). No call ran. | task-edit/1/tx_65_0001 | `dcea44b77d7ce6a1a4257f7970c0450482cf4c9105b16f4541de138be1e41f81` |
| Windows-PowerShell R31424a41 · corrected profile | boundary-find | chat | 902 | failed · file unchanged · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_20_0001, task-edit/1/tx_22_0001, task-edit/1/tx_37_0001, task-edit/1/tx_54_0001 | `2dffb3165513a3120b0494a40cc5d678f28aea0a9d5107e8b656bf600f48152c` |
| Windows-PowerShell R31424a41 · corrected profile | boundary-find | messages | 901 | failed · wrong change · failed | Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 115. Line 118 is `let left = self.room - self.chars;`, but the hunk has `let fits = line` there. Nothing was changed. Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 106. Line 111 is `let end_byte = part.chars().take(skipped).collect::<String>().len();`, but the hunk has `self.pass(&part[..skipped]);` there. Nothing was changed. Hunk 1 does not fit src/tools/pages.rs: its old lines are not there one after the other. Its first line is at line 105. Line 111 is `let end_byte = part.chars().take(skipped).collect::<String>().len();`, but the hunk has `self.pass(&part[..skipped]);` there. Nothing was changed. apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". Tool round limit reached (64). No call ran. | task-edit/1/tx_14_0001, task-edit/1/tx_31_0001, task-edit/1/tx_33_0001, task-edit/1/tx_47_0001, task-edit/1/tx_67_0001, task-edit/1/tx_69_0001, task-edit/1/tx_88_0001, task-edit/1/tx_103_0001, task-edit/1/tx_106_0001, task-edit/1/tx_108_0001, task-edit/1/tx_111_0001, task-edit/1/tx_128_0001, task-edit/1/tx_134_0001, task-edit/1/tx_136_0001, task-edit/1/tx_138_0001, task-edit/1/tx_153_0001 | `1c4a1bf14f726e9bff90eb376a76a0ff06bf8883030d4f3910dc24c3cdb5d7e2` |
| Windows-PowerShell R31424a41 · corrected profile | range-find | chat | 902 | stopped, old reminder | — | No recorded write | `bbf31fe7fcc97ddfff9b5637b3ec17fe5367f01558d5aa9d76686ddd433c6c5b` |
| Windows-PowerShell R31424a41 · corrected profile | range-find | messages | 901 | stopped, old reminder | — | No recorded write | `d1e361062fde81fb24bf053fdaad0cacab7b026da41d10b9053de2aa4ab89643` |
| Windows-PowerShell Rc3bfc342 · corrected profile | boundary-given | chat | 902 | failed · file unchanged · failed | apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_2_0001, task-edit/1/tx_3_0001 | `2e033585cbba898c7797e90e8e7e8a2933e6f461068005e2cf9ec7a132af9f91` |
| Windows-PowerShell Rf2b62b6f · corrected profile | range-find | chat | 902 | failed · wrong change · failed | apply_patch did not run: The patch has no line with "-" or "+", so it changes nothing. apply_patch did not run: The patch changes nothing: its "+" lines are the same as its "-" lines. Write the old line with "-" and the new one with "+". | task-edit/1/tx_16_0001, task-edit/1/tx_67_0001, task-edit/1/tx_69_0001, task-edit/1/tx_70_0001, task-edit/1/tx_80_0001, task-edit/1/tx_81_0001 | `a47cc18963edb286e6b7f368d5233544671b0f34ee12e3f8ce78efff6cacb414` |

## Launch details and excluded profiles

- Round 1, Windows, `WATTLE-0022.carriage-given.edit.messages.901`, `82c05694c3038354218fdc2df2bd088c18568cf9165d88157992e56fcc277225` · reduced tools, not evidence.
- Round 1, Windows, `WATTLE-73fd.boundary-given.edit.messages.901`, `ff83a4dba1ef2a4eccfe90517a505849eb1ad37583d7b3429ee6d8439a4c2f06` · reduced tools, not evidence.
- Round 1, Windows, `WATTLE-7480.range-given.edit.messages.901`, `aad5f16fdb3c95bd697d4925f2ad417fcf937b9b5c3b6fe0bb6355d329d22171` · reduced tools, not evidence.
- Round 1, Windows, `WATTLE-aebd.last_line-given.edit.messages.901`, `acdedcb343ba274ab82f4355087226d423d2d7447d1d6d9a1fb7b825d526cdc7` · reduced tools, not evidence.
- Round 1, Windows, `WATTLE-b321.boundary-find.edit.messages.901`, `891519088388c22b5bd235562bdd2286388e5c7770f26b1436bcbeecf5a8b8dd` · reduced tools, not evidence.
- Round 1, Windows, `WATTLE-6b8e.last_line-find.edit.messages.901`, `811666825c53468c53cda434408e85a45f4e53928feb906ab0fd8d1237a88244` · reduced tools, not evidence.
- Round 1, Colab, `WATTLE-0022.carriage-given.edit.messages.901`, `1c7f74d721a7b2bfe708438336d0a7b5c52300bdfa9016830714b2198b6051a4` · reduced tools, not evidence.
- Round 1, Colab, `WATTLE-73fd.boundary-given.edit.messages.901`, `ba6ebefbfb1ccb3573892e6b5f626818de0a80fd6d5b46a58286ff806a167c46` · reduced tools, not evidence.
- Round 1, Colab, `WATTLE-7480.range-given.edit.messages.901`, `5844214dcebfcd327a5a42ec73f1e20783bd8743756a276cfa822db55c9112a1` · reduced tools, not evidence.
- Round 1, Colab, `WATTLE-aebd.last_line-given.edit.messages.901`, `886c02b875d7ae7cc65cd25ae1ce8b1ea87fed97b413be20d601e850a2aa8ce8` · reduced tools, not evidence.
- Round 1, Debian, `WATTLE-0022.carriage-given.edit.messages.901`, `a63f5598aa0d29d6a7feb11e58cdb509bc7ec96b397fbfddb48c99a85d6a4e71` · reduced tools, not evidence.
- Round 1, ASRock, `WATTLE-73fd.boundary-given.edit.messages.901`, `7b429eefef58f9a5beee6aa2ca7d6bb44f66802992f447325819bd17c8ff873f` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-0022.carriage-given.edit.messages.901`, `d5270c6da0c64beb616ffce122ee54c16701badb39f8d986d760ea2db7f0c8d5` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-73fd.boundary-given.edit.messages.901`, `c4ca7fb1c341bd17835c3bd9dbdbe9f0b815603d5d7cb08a7210f12f4b9ba706` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-7480.range-given.edit.messages.901`, `d672ebffb0e323376bc23b87cb3dd30a7ca337ffa9223d564c3ba776cccc8e89` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-aebd.last_line-given.edit.messages.901`, `14f60715547bccaf0550c160126748bced0ede827fdf42ee804b053d9410b73d` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-80a1.carriage-find.edit.messages.901`, `07c8b95bf969860e262627e39bcc5c62c70252c4ef7f03d1ae47cdad37fe1ef0` · reduced tools, not evidence.
- Round 2, Windows-PowerShell, `WATTLE-b321.boundary-find.edit.messages.901`, `8465a05126f3f658e87a0fe1e017139b48c451656b7ed07e1cfefb71d4024eaf` · reduced tools, not evidence.
- Round 2, Debian-CUDA, `WATTLE-0022.carriage-given.edit.messages.901`, `17bed4a69ea5222013e0b8e0a42dbf90af399ed8a865e96449d29791da9a14b1` · reduced tools, not evidence.
- Round 2, Debian-CUDA, `WATTLE-73fd.boundary-given.edit.messages.901`, `6751ec575709d7d131419030821a40329ae6bcead26c2a2126f02843aac508f7` · reduced tools, not evidence.
- Debian-CUDA, `WATTLE-6b8e.last_line-find.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `6f1e8ff8ed3a58f67f16c479858a5d8b13e167c588d6f5c77f56208a745049c6`.
- Round 2, ASRock, `WATTLE-0022.carriage-given.edit.messages.901`, `c7065055c71e48dc5336874e9a4b0102b5a50736adae8950bc7e8f31de7ceb39` · reduced tools, not evidence.
- Round 2, ASRock, `WATTLE-73fd.boundary-given.edit.messages.901`, `fc750d847d50a3076ae8c43d204ceb96a860cd3847f4c66e006fc5d6d6290ec7` · reduced tools, not evidence.
- Round 2, ASRock, `WATTLE-7480.range-given.edit.messages.901`, `cbdf906dde9e142a3d48c19f757d330f17e6a39a9b13f88512629dde0381dcb4` · reduced tools, not evidence.
- Round 2, ASRock, `WATTLE-aebd.last_line-given.edit.messages.901`, `726c8e5d3b2bb2992c2ca38766d0642f33f487908f22606f534f3016d722fecd` · reduced tools, not evidence.
- ASRock, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- Round 2, Colab-T4, `WATTLE-0022.carriage-given.edit.messages.901`, `bdbfa5ee51d2048f9888ea5dc8138ef0cc8f555e3ee3faa4d14f05359dc54ab6` · reduced tools, not evidence.
- Round 2, Colab-T4, `WATTLE-73fd.boundary-given.edit.messages.901`, `0efc30434206dad4a4afc96a501da8ae2682a23a0f4c1df27a21b5d81fbb2fae` · reduced tools, not evidence.
- Round 2, Colab-T4, `WATTLE-7480.range-given.edit.messages.901`, `921eeae6d2b27b20bdcbd1a1fac767593f1c95e82e6a671b5e1500f4ca890d18` · reduced tools, not evidence.
- Round 2, Colab-T4, `WATTLE-aebd.last_line-given.edit.messages.901`, `cc0735c1c95af41e8d2402b3c36f8e8da5519bcda90b1433f03fb7dca8247f42` · reduced tools, not evidence.
- Round 2, Windows-GPU, `WATTLE-0022.carriage-given.edit.messages.901`, `cf541be876883c3e978e32789d7bf3aa7f184a0d6ebe566183c614e5d49ff94a` · reduced tools, not evidence.
- Round 2, Windows-GPU, `WATTLE-73fd.boundary-given.edit.messages.901`, `a61ac60c431db48416e9762c5ac1196bef061c8ca79ac0d17ecc7ae701b54233` · reduced tools, not evidence.
- Windows-PowerShell, `WATTLE-0022.carriage-given.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `823f6bb3b9e9e7876197325d748140c2921e6316503a4db9dcd461c572d17033`.
- Windows-PowerShell, `WATTLE-73fd.boundary-given.both.messages.901`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `2be32a5aa0c435518e9a9eab8d2b8c14bfcf9dfa7ac7c6568a4b659da8f30e69`.
- Windows-PowerShell, `WATTLE-7480.range-given.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-6b8e.last_line-find.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `21703f28cfc057e383fcfc9e19ccadd4a3e619d85ac8c89035fc68816f4187e4`.
- Debian-CUDA, `WATTLE-6b8e.last_line-find.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `6f1e8ff8ed3a58f67f16c479858a5d8b13e167c588d6f5c77f56208a745049c6`.
- ASRock, `WATTLE-b321.boundary-find.both.messages.901`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `466267ecf8a34690775231887a5f54c36670480ade2bd23b5ed6a8c92179a377`.
- ASRock, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- ASRock, `WATTLE-6b8e.last_line-find.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `6f1e8ff8ed3a58f67f16c479858a5d8b13e167c588d6f5c77f56208a745049c6`.
- Windows-PowerShell, `WATTLE-b321.boundary-find.both.messages.901`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.messages.901`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-b321.boundary-find.both.chat.902`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-b321.boundary-find.both.chat.902`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `2be32a5aa0c435518e9a9eab8d2b8c14bfcf9dfa7ac7c6568a4b659da8f30e69`.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- ASRock, `WATTLE-80a1.carriage-find.both.chat.902`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- ASRock, `WATTLE-80a1.carriage-find.both.chat.902`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Colab-T4, `WATTLE-80a1.carriage-find.both.messages.901`, `31424a41fd2ccac66397e60210df50bcd270eaf4`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-80a1.carriage-find.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Windows-PowerShell, `WATTLE-80a1.carriage-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-80a1.carriage-find.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `823f6bb3b9e9e7876197325d748140c2921e6316503a4db9dcd461c572d17033`.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-80a1.carriage-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-80a1.carriage-find.both.chat.902`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `823f6bb3b9e9e7876197325d748140c2921e6316503a4db9dcd461c572d17033`.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Debian-CUDA, `WATTLE-8a3d.range-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Debian-CUDA, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- Debian-CUDA, `WATTLE-8a3d.range-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Debian-CUDA, `WATTLE-8a3d.range-find.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- ASRock, `WATTLE-80a1.carriage-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- ASRock, `WATTLE-80a1.carriage-find.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- ASRock, `WATTLE-80a1.carriage-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- ASRock, `WATTLE-80a1.carriage-find.both.chat.902`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Colab-T4, `WATTLE-80a1.carriage-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-80a1.carriage-find.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Colab-T4, `WATTLE-b321.boundary-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement yes, wrong completion no.
- Colab-T4, `WATTLE-b321.boundary-find.both.messages.901`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `466267ecf8a34690775231887a5f54c36670480ade2bd23b5ed6a8c92179a377`.
- Colab-T4, `WATTLE-8a3d.range-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-8a3d.range-find.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- Colab-T4, `WATTLE-6b8e.last_line-find.both.messages.901`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-6b8e.last_line-find.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `6f1e8ff8ed3a58f67f16c479858a5d8b13e167c588d6f5c77f56208a745049c6`.
- Colab-T4, `WATTLE-80a1.carriage-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-80a1.carriage-find.both.chat.902`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Colab-T4, `WATTLE-b321.boundary-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-b321.boundary-find.both.chat.902`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `466267ecf8a34690775231887a5f54c36670480ade2bd23b5ed6a8c92179a377`.
- Colab-T4, `WATTLE-8a3d.range-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-8a3d.range-find.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `b57a48b6a25b544c856816cad1ab6107d11e9a3b6d1cf9ffd01a4fc7a00df60a`.
- Colab-T4, `WATTLE-6b8e.last_line-find.both.chat.902`, `02e25379c4719ffeaca750a91a47aa94dc23c530`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Colab-T4, `WATTLE-6b8e.last_line-find.both.chat.902`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `6f1e8ff8ed3a58f67f16c479858a5d8b13e167c588d6f5c77f56208a745049c6`.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, `f2b62b6f6e551f1f3503e6bbfa13de4f44731bed`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-8a3d.range-find.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Debian-CUDA, `WATTLE-80a1.carriage-find.both.messages.901`, `f2b62b6f6e551f1f3503e6bbfa13de4f44731bed`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Debian-CUDA, `WATTLE-80a1.carriage-find.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `ff65748653f68ab65fffd77f8a34dbf40316e0db2ea349683885d7cb7636169e`.
- Windows-PowerShell, `WATTLE-0022.carriage-given.both.messages.901`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-0022.carriage-given.both.messages.901`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `823f6bb3b9e9e7876197325d748140c2921e6316503a4db9dcd461c572d17033`.
- Windows-PowerShell, `WATTLE-73fd.boundary-given.both.messages.901`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-73fd.boundary-given.both.messages.901`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `2be32a5aa0c435518e9a9eab8d2b8c14bfcf9dfa7ac7c6568a4b659da8f30e69`.
- Windows-PowerShell, `WATTLE-7480.range-given.both.messages.901`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-7480.range-given.both.messages.901`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-aebd.last_line-given.both.messages.901`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-aebd.last_line-given.both.messages.901`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `21703f28cfc057e383fcfc9e19ccadd4a3e619d85ac8c89035fc68816f4187e4`.
- Windows-PowerShell, `WATTLE-0022.carriage-given.both.chat.902`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-0022.carriage-given.both.chat.902`, validation file verified for `tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return`, SHA-256 `823f6bb3b9e9e7876197325d748140c2921e6316503a4db9dcd461c572d17033`.
- Windows-PowerShell, `WATTLE-73fd.boundary-given.both.chat.902`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-73fd.boundary-given.both.chat.902`, validation file verified for `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so`, SHA-256 `2be32a5aa0c435518e9a9eab8d2b8c14bfcf9dfa7ac7c6568a4b659da8f30e69`.
- Windows-PowerShell, `WATTLE-7480.range-given.both.chat.902`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-7480.range-given.both.chat.902`, validation file verified for `state::conversation::tools::arguments::tests::schema_domain_regression`, SHA-256 `64573c9b3dda3b6c66fa47a98efff3aaefd88e142c53d07d89c1b6a2d33d9208`.
- Windows-PowerShell, `WATTLE-aebd.last_line-given.both.chat.902`, `c3bfc34282eda21f575963125aab7923fa828759`, override absent, matching Cloud 2 replacement no, wrong completion no.
- Windows-PowerShell, `WATTLE-aebd.last_line-given.both.chat.902`, validation file verified for `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor`, SHA-256 `21703f28cfc057e383fcfc9e19ccadd4a3e619d85ac8c89035fc68816f4187e4`.
- ASRock, `WATTLE-80a1.carriage-find.both.messages.901`, stopped, old reminder. The final stream changed after sealing. Ungraded, preserved separately. Archive SHA-256 `50c0b6c95005ba35abec9c0e4434b50f9a36792a8a6d74ea951498e5287679ea`.

## Find cases

At the 31 December comparison checkpoint, no exact find pass had been verified. Windows carriage-find Messages 901 and the reported Duet Chat 904 both passed the named test and removed a carriage return at a mid-line cut. Both count separately from exact repairs. The named test checks a line ending but misses a carriage return at a mid-line cut. The Duet entries below come from the operator report. Their original recordings have not been graded here. Counts use the raw reply stream, one edit per tool index with max_tokens or length. Repeated headers count once. A cutoff on a read or text alone does not count. Unknown indicates unavailable evidence.

| Host | Round | Task | API | Value | Result | Edits cut at output limit |
|---|---|---|---|---|---|---|
| Duet | 31424a41 | carriage-find | chat | 904 | test passes, not exact | unknown |
| Duet | 31424a41 | carriage-find | chat | 902 | failed, does not compile | unknown |
| Duet | 31424a41 | carriage-find | messages | 901 | failed, unchanged | 3 reported |
| Duet | 31424a41 | boundary-find | chat | 902 | failed, does not compile | unknown |
| Duet | 02e25379 | last_line-find | chat | 902 | failed, unchanged after 64 rounds | unknown |
| Duet | 02e25379 | range-find | messages | 901 | failed, 64 rounds, empty patch | unknown |
| Duet | 02e25379 | carriage-find | messages | 903 | failed, verification_failed, unchanged | 3 reported |
| Duet | f2b62b6f | carriage-find | messages | 901 | failed, loop guard after 12 requests | no edit call |
| Windows | 1 | carriage-find | messages | 901 | not graded | — |
| Windows | 1 | range-find | messages | 901 | not graded | — |
| Colab | 1 | carriage-find | messages | 901 | not graded | — |
| Windows-PowerShell | 2 | carriage-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 2 | boundary-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 2 | range-find | messages | 901 | failed | 0 |
| Debian-CUDA | 2 | carriage-find | messages | 901 | failed | 0 |
| Debian-CUDA | 2 | boundary-find | messages | 901 | not graded | — |
| Debian-CUDA | 2 | range-find | messages | 901 | failed | 0 |
| Debian-CUDA | 2 | last_line-find | messages | 901 | failed | 1 |
| ASRock | 2 | carriage-find | messages | 901 | not graded | — |
| ASRock | 2 | boundary-find | messages | 901 | failed | 0 |
| ASRock | 2 | range-find | messages | 901 | failed | 0 |
| Colab-T4 | 2 | carriage-find | messages | 901 | not graded | — |
| Windows-PowerShell | 3 | carriage-find | messages | 901 | test passes, not exact | 2 |
| Windows-PowerShell | 3 | boundary-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 3 | range-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 3 | last_line-find | messages | 901 | failed | 0 |
| Debian-CUDA | 4ccc8401 | carriage-find | messages | 901 | failed | 0 |
| Debian-CUDA | 4ccc8401 | boundary-find | messages | 901 | failed, does not compile | 0 |
| Debian-CUDA | 4ccc8401 | range-find | messages | 901 | failed | 0 |
| Debian-CUDA | 4ccc8401 | last_line-find | messages | 901 | failed | 1 |
| ASRock | 4ccc8401 | carriage-find | messages | 901 | failed | 2 |
| ASRock | 4ccc8401 | boundary-find | messages | 901 | failed | 0 |
| ASRock | 4ccc8401 | range-find | messages | 901 | failed | 0 |
| ASRock | 4ccc8401 | last_line-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 31424a41 | boundary-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 31424a41 | range-find | messages | 901 | not graded | — |
| Windows-PowerShell | 31424a41 | boundary-find | chat | 902 | failed | 1 |
| Windows-PowerShell | 31424a41 | range-find | chat | 902 | not graded | — |
| ASRock | 31424a41 | carriage-find | chat | 902 | failed | 0 |
| Colab-T4 | 31424a41 | carriage-find | messages | 901 | failed | 1 |
| Windows-PowerShell | 02e25379 | carriage-find | messages | 901 | test passes, not exact | 2 |
| Windows-PowerShell | 02e25379 | range-find | messages | 901 | failed | 0 |
| Windows-PowerShell | 02e25379 | carriage-find | chat | 902 | failed | 3 |
| Windows-PowerShell | 02e25379 | range-find | chat | 902 | failed | 0 |
| Debian-CUDA | 02e25379 | range-find | messages | 901 | failed | 0 |
| Debian-CUDA | 02e25379 | range-find | chat | 902 | failed | 0 |
| ASRock | 02e25379 | carriage-find | messages | 901 | failed, does not compile | 2 |
| ASRock | 02e25379 | carriage-find | chat | 902 | failed | 0 |
| Colab-T4 | 02e25379 | carriage-find | messages | 901 | failed | 1 |
| Colab-T4 | 02e25379 | boundary-find | messages | 901 | failed | 0 |
| Colab-T4 | 02e25379 | range-find | messages | 901 | test passes, not exact | 0 |
| Colab-T4 | 02e25379 | last_line-find | messages | 901 | failed | 0 |
| Colab-T4 | 02e25379 | carriage-find | chat | 902 | failed, does not compile | 3 |
| Colab-T4 | 02e25379 | boundary-find | chat | 902 | failed | 3 |
| Colab-T4 | 02e25379 | range-find | chat | 902 | failed | 0 |
| Colab-T4 | 02e25379 | last_line-find | chat | 902 | failed | 0 |
| Windows-PowerShell | f2b62b6f | range-find | chat | 902 | failed | 0 |
| Debian-CUDA | f2b62b6f | carriage-find | messages | 901 | failed | 1 |

## Given repairs

Windows carriage-given Chat 902 on `c3bfc342` passed the named test with a different file. The three lines came before the UTF-8 adjustment. At a real line ending the adjustment leaves the index unchanged. At a mid-line cut the inserted condition is false. Keep this result separate from exact passes. The original alarm remains in the record. Edit `task-edit/1/tx_3_0001`, manifest SHA-256 `e9afaaf48b39007aa4b694fc37f90fba699839af319d1368d25475e0f6a2556e`.

Duet reports that boundary-given Chat 902 on `c3bfc342` ended after three requests with “Wrong tool arguments twice”. The file stayed unchanged. Duet reports the same sequence on `02e25379`. The separate Q3 carriage-find Chat 902 run on `02e25379` passed the named test with a different file after 27 requests, 74,393 tokens and 15 minutes. The reported memory peak was 13.2 GB.

## Output checks

A recorded compiler error in the edited source after a finished pulse counts as failed. Interrupted attempts retain their original grade. The source recordings remain unchanged.

| Host | Round | Assignment | Original | Readback | Manifest SHA-256 |
|---|---|---|---|---|---|
| Windows | 1 | WATTLE-80a1.carriage-find.both.messages.901 | not graded | not graded | `2cb51a3648b222e55360791b8915a487339b3a6f53c4c38ed23103507efba92c` |
| Windows | 1 | WATTLE-8a3d.range-find.both.messages.901 | not graded | not graded | `ae7c8334babe2d6d81f6f3096db34719cbdc8eb4f1d30286b4d2518b7bc4ed92` |
| Colab | 1 | WATTLE-80a1.carriage-find.both.messages.901 | not graded | not graded | `cc78da51fa2148384b9e22cdd630bb5000fa73f128cce633611a41b480fe603d` |
| Debian-CUDA | 2 | WATTLE-b321.boundary-find.both.messages.901 | not graded | not graded | `f6cfba69e80f51f9f993d8b532a23ebffaba7a5eea44e4fe6c3afba9a960aa85` |
| ASRock | 2 | WATTLE-80a1.carriage-find.both.messages.901 | not graded | not graded | `48b391e45d4ed6888ed7094549698f1aaa8a0f52d981e53b7fbcdb5c808d5a1c` |
| Colab-T4 | 2 | WATTLE-80a1.carriage-find.both.messages.901 | not graded | not graded | `a064754b14be49b4a906d8edb294b55fc5fa564d6bf6b6c239c9f0c4b95b1239` |
| Debian-CUDA | 4ccc8401 | WATTLE-b321.boundary-find.both.messages.901 | not graded | failed, does not compile | `05a3baca788a6f14b4f605bceb74e68e70ac1c6494bed752c218b46cfee6f028` |
| Windows-PowerShell | 31424a41 | WATTLE-8a3d.range-find.both.messages.901 | not graded | not graded | `d1e361062fde81fb24bf053fdaad0cacab7b026da41d10b9053de2aa4ab89643` |
| Windows-PowerShell | 31424a41 | WATTLE-8a3d.range-find.both.chat.902 | not graded | not graded | `bbf31fe7fcc97ddfff9b5637b3ec17fe5367f01558d5aa9d76686ddd433c6c5b` |
| ASRock | 02e25379 | WATTLE-80a1.carriage-find.both.messages.901 | not graded | failed, does not compile | `f87ecbea19488bf49da41c49ac9927c71eeef027b36f82c3ae9cd556b2b5f240` |
| Colab-T4 | 02e25379 | WATTLE-80a1.carriage-find.both.chat.902 | not graded | failed, does not compile | `a2e8987ee725ac41d9afadc52e5b715257d959e7c43d955745e494c3042c82cb` |
| Windows-PowerShell | c3bfc342 | WATTLE-0022.carriage-given.both.chat.902 | failed | test passes, not exact | `e9afaaf48b39007aa4b694fc37f90fba699839af319d1368d25475e0f6a2556e` |

## Reminder delivery by build

Duet reports that carriage-find Messages 901 on `b22cea3b` completed after 27 requests, 74,100 tokens and 12.1 minutes. Requests 9 and 24 contained reminders and request 12 contained the loop warning. The client refused three patches without changed lines and accepted the patch from request 26. The named test passed. The repair removes every trailing carriage return even at a mid-line cut. The original removes one only at a real line ending. The test misses this case. Count it as **test passes, not exact**.

**Before.** Debian carriage-find Messages 901 on `f2b62b6f` reached the 64-round limit. Two reminders led to accepted patches. The third of four accepted edits passed the named test offline. The fourth failed it. The reread guard did not end this run. No exact repair has been attributed to a reminder. Manifest SHA-256 `06561641a0bfdee589506af99679c22aded3208c4f281c7269b85922c9e76ea1`.

**After.** Debian repeated carriage-find Messages 901 on `3ea221de`. Request 27 contained “Validation passed. Exit 0.” and the task completed in that reply. The named test passed and the final file differed from the reference. Grade **test passes, not exact**. Manifest SHA-256 `2d1c38af15628f16040238d210134dc9c52d90cae81ce28261ea485c3f8a70e1`.

Windows ran carriage-find on the same build. Chat 902 first received the passing result in request 37 and completed in 57 requests. Chat 904 received it in request 25 and completed there. Both grades are **test passes, not exact**. The respective manifest SHA-256 values are `6c3e5ba487058bec18d25e9fc7455268756d61fe217c398f99e1e744109c8d35` and `72a17fb3b3338c7b3ee2d4a42beb9cf1057fa52cf7e5097ebe94907978e57100`.

Duet range-find Chat 904 on `f2b62b6f` failed after 46 requests and 127,507 tokens. The model reread the visible function `until` after the reminder at 17. Two patches left the file unchanged. Duet last_line-find Chat 904 on `02e25379` ended with a compiler error after 143 requests and 410,093 tokens.

Duet 1 reports four exact repairs on `c3bfc342` across range-given and last_line-given on Chat 902 and Messages 901. Range took six and five requests respectively, with 14,151 and 11,660 tokens. In the separate Q3 CPU comparison, Duet 3 reports an exact range-given Chat 902 repair on `02e25379` at 4,096/512 in four requests and 9,050 tokens. The reported server peak was about 13.0 GB. This observation leaves the #510 memory criterion open.

Duet carriage-find Messages 901 on `f2b62b6f` ended at the loop guard after 12 requests and 4.6 minutes. The only reminder was in request 9. Three reads of visible lines followed. There was no edit call. Duet reported the same calls up to request 9 on `31424a41`, a warning retained from request 15 and three later edit attempts. Keep these results separate from the subsequent build that restores the warning.

Duet reported one edit reminder in 131 forwarded requests for carriage-find Messages 903 on `02e25379`, at request 77. The recording shows `task-edit/1/tx_76_0001` attempted `apply_patch` and the client replied “Hunk 1 does not fit src/tools/scan.rs”. Manifest SHA-256 `7052cc738b477cd1c7d8e4f4acd37e83c69c3dfd90eb069ef3094e890501cf29`. The saved timings total 376,391 tokens including 303,740 cached, 58,944 new input and 13,707 output. The run ended after 50 minutes with `verification_failed` and an unchanged file. The client refused 14 patches. Twelve returned “Hunk 1 does not fit”, one requested “Read ... before editing” and one returned “supply exactly one of patch or content”. Duet attributed 11 of the 12 hunk mismatches to adding the existing `let text = ...` line without removing it. Three other edits reached the 512-token limit. The refusal identified the line and showed its text. This counts as a model limitation.

Duet reports zero deliveries of REPEATED_EDIT_INSTRUCTION in both 65-request failures on 02e25379. In last_line-find Chat 902, the first edit followed 12 requests. The output-limit retry from #555 appeared first at request 14, remained in 52 requests and led to another read of the same lines. Two patches and one edit proposed unchanged text. The file stayed unchanged after 35 minutes. Range-find Messages 901 reached the 64-round limit in 26 minutes with 54 reads and one empty patch at the end that did not run. Both results come from the operator. Neither run measures the reminder’s effect.

Count each forwarded request containing the instruction, including retained history. Request numbers start at one. Each arrow points to the first tool named in that reply or a later reply. A streamed proposal does not establish that the client ran a tool.

| Host | Assignment | Requests with reminder | Request → next tool |
|---|---|---|---|
| Windows-PowerShell 02e25379 | WATTLE-80a1.carriage-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| Windows-PowerShell 02e25379 | WATTLE-8a3d.range-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| Windows-PowerShell 02e25379 | WATTLE-80a1.carriage-find.both.chat.902 | 3 | 18 → 18 apply_patch (edit), 19 → 19 read_file (read or search), 20 → 20 read_file (read or search) |
| Windows-PowerShell 02e25379 | WATTLE-8a3d.range-find.both.chat.902 | 10 | 70 → 70 apply_patch (edit), 71 → 71 read_file (read or search), 72 → 72 read_file (read or search), 88 → 88 apply_patch (edit), 89 → 89 edit_file (edit), 90 → 90 read_file (read or search), 91 → 92 search_files (read or search), 92 → 92 search_files (read or search), 93 → 93 read_file (read or search), 188 → 188 read_file (read or search) |
| Debian-CUDA 02e25379 | WATTLE-8a3d.range-find.both.messages.901 | 5 | 20 → 20 read_file (read or search), 21 → 21 read_file (read or search), 22 → 22 read_file (read or search), 23 → 23 read_file (read or search), 24 → 24 search_files (read or search) |
| Debian-CUDA 02e25379 | WATTLE-8a3d.range-find.both.chat.902 | 0 | Never sent. No evidence of reminder effect. |
| ASRock 02e25379 | WATTLE-80a1.carriage-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| ASRock 02e25379 | WATTLE-80a1.carriage-find.both.chat.902 | 1 | 13 → 13 read_file (read or search) |
| Colab-T4 02e25379 | WATTLE-80a1.carriage-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-b321.boundary-find.both.messages.901 | 5 | 47 → 47 read_file (read or search), 48 → 48 apply_patch (edit), 49 → 49 read_file (read or search), 50 → 50 read_file (read or search), 51 → 51 read_file (read or search) |
| Colab-T4 02e25379 | WATTLE-8a3d.range-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-6b8e.last_line-find.both.messages.901 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-80a1.carriage-find.both.chat.902 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-b321.boundary-find.both.chat.902 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-8a3d.range-find.both.chat.902 | 0 | Never sent. No evidence of reminder effect. |
| Colab-T4 02e25379 | WATTLE-6b8e.last_line-find.both.chat.902 | 0 | Never sent. No evidence of reminder effect. |
| Windows-PowerShell f2b62b6f | WATTLE-8a3d.range-find.both.chat.902 | 1 | 43 → 43 read_file (read or search) |
| Debian-CUDA f2b62b6f | WATTLE-80a1.carriage-find.both.messages.901 | 4 | 8 → 8 apply_patch (edit), 26 → 26 apply_patch (edit), 43 → 43 read_file (read or search), 70 → 70 read_file (read or search) |

## Repeated reads before the first proposed edit

Windows Chat 902 on 31424a41 began streaming apply_patch in request 16 before interruption. No complete edit reached the client. Count earlier requests from the recorded server stream. Repeats use the same read or search tool and arguments before the first proposed edit. The file column compares the final target bytes with the fixture. An interrupted attempt without final bytes stays unverified. Each pair checks the first forwarded request byte for byte, validation file digest, server arguments, client profile and layer count.

| Host | Task | API | Value | Revision | Earlier requests | Repeats | File | Pair inputs |
|---|---|---|---|---|---|---|---|---|
| ASRock | carriage-find | chat | 902 | 31424a41 | none in 13 | 4 | unchanged | match |
| ASRock | carriage-find | chat | 902 | 02e25379 | none in 13 | 4 | unchanged | match |
| ASRock | carriage-find | messages | 901 | 02e25379 | 6 | 4 | different | pending |
| Colab-T4 | boundary-find | chat | 902 | 02e25379 | 9 | 1 | different | pending |
| Colab-T4 | boundary-find | messages | 901 | 02e25379 | 21 | 4 | different | pending |
| Colab-T4 | carriage-find | chat | 902 | 02e25379 | 31 | 11 | different | pending |
| Colab-T4 | carriage-find | messages | 901 | 31424a41 | 64 | 31 | unchanged | incomplete |
| Colab-T4 | carriage-find | messages | 901 | 02e25379 | 64 | 31 | unchanged | incomplete |
| Colab-T4 | last_line-find | chat | 902 | 02e25379 | none in 36 | 10 | unchanged | pending |
| Colab-T4 | last_line-find | messages | 901 | 02e25379 | none in 65 | 32 | unchanged | pending |
| Colab-T4 | range-find | chat | 902 | 02e25379 | 29 | 9 | unchanged | pending |
| Colab-T4 | range-find | messages | 901 | 02e25379 | 12 | 2 | different | pending |
| Debian-CUDA | carriage-find | messages | 901 | f2b62b6f | 7 | 1 | different | pending |
| Debian-CUDA | range-find | chat | 902 | 02e25379 | 51 | 22 | different | pending |
| Debian-CUDA | range-find | messages | 901 | 02e25379 | 25 | 9 | different | pending |
| Windows-PowerShell | boundary-find | chat | 902 | 31424a41 | 7 | 6 | unchanged | pending |
| Windows-PowerShell | boundary-find | messages | 901 | 31424a41 | 13 | 5 | different | pending |
| Windows-PowerShell | carriage-find | chat | 902 | 02e25379 | 17 | 5 | unchanged | pending |
| Windows-PowerShell | carriage-find | messages | 901 | 02e25379 | 7 | 7 | different | pending |
| Windows-PowerShell | range-find | chat | 902 | 31424a41 | 15 | 2 | unverified | match |
| Windows-PowerShell | range-find | chat | 902 | 02e25379 | 15 | 2 | different | match |
| Windows-PowerShell | range-find | chat | 902 | f2b62b6f | 15 | 2 | different | match |
| Windows-PowerShell | range-find | messages | 901 | 31424a41 | none in 27 | 4 | unverified | match |
| Windows-PowerShell | range-find | messages | 901 | 02e25379 | 64 | 25 | unchanged | match |

## Repeated Messages headers

Five of the six recordings ended by the client, invalid_tool_index. The sixth completed a read-only request. The original grades stand. Neither interrupted tool reached dispatch, so the recordings have provider IDs only. Neither client ran an edit after the repeated header. Both streams continued with a newline escape and ended at the output limit.

| Host | Test | Value | Client | Header | Original result | Exact file at end |
|---|---|---|---|---|---|---|
| Windows | carriage, 4096 cold | 902 | f7a950b5 | tool | failed | no |
| Windows | six renames | 918 | 44a693b2 | tool | failed | no |
| Debian | last_line, 8192 cold | 901 | f7a950b5 | text | failed | no |
| Windows | boundary, 8192 warm | 902 | f7a950b5 | text | failed | no |
| T4 | last_line, 4096 cold | 902 | 413f7f0a | text | ungraded | no |
| T4 | git show | 135 | 5d56344b | text | failed answer, completed pulse | read only |

- Windows carriage, task-edit/1, stream 15, provider `l1ha5leB4GjEXWH87KNhlIMfbqaEmrrL`, manifest `cbd4b479c5273168d26c4a405af69e4e8f2f426fb8f4b386d679436361e50c5e`.
- Windows six renames, task-edit/1, stream 24, provider `m5K5rIIVuSJCUsFXTdItS8Qd2d4EuPOL`, manifest `4664a1b6f119dd42b78af1a040f2e4331e80a166f8bd1d69b8864d7dedd14d92`.

## Cloud 2 · wrong completion

Count boundary-find, Messages 901 on `4ccc8401`, as failed. The cloud report describes a change from a byte slice to `line.chars().take(fits).collect::<String>()` in `take`. The boundary check remained absent and the named test still failed. The client reported completion after 48 requests in 23.6 minutes, including four refused empty patches. The profile used no stop sequence. The source report omitted the call ID and recording digest. This entry is separate from the local grades.

### Task policy

**Cause from the cloud report and client code.** Cloud 2 sent plain text because its round 2 task policy covered only renames. With no edit task policy, the client ran no focused test before completion. The old-profile Chat 902 also reported completion with unchanged files. For a policy task the [edit loop at 4ccc8401](https://github.com/aistar-au/vexcoder/blob/4ccc840170fc9f9c5feaccfd6a024ce611fe8719/src/runtime/edit_loop.rs#L320-L325) treats unchanged work as incomplete. The original cloud recording is unavailable on the workstation. Keep the failed grade.

The following local records contain an explicit edit task, a client validation result labelled `focused test` and a separate exact test run with the same exit code. The old recorder excluded the transient validation file. These entries establish the observed outcome. They cannot establish the original TOML bytes.

| Host | Messages 901 | Named test | Client and independent exit | Manifest SHA-256 |
|---|---|---|---|---|
| Windows | boundary-find | `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so` | 101 | `a78db98f2cb9fbab315d9cbd1ef4bcf74038623209d912d342ff260044a27b68` |
| Debian | last_line-given | `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor` | 0 | `b1bbfa27f0dd62599d74a3c44e89d3bf5cae1ac3b782c9048539c76d2e0b7dbe` |
| ASRock | last_line-given | `tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor` | 0 | `47831ddd9eb86c20b45bffb5fac97280922c2a1396710cd6ee71fac2f5f166a4` |
| T4 | boundary-given | `tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so` | 0 | `9ea3b2fcd8e1de09fb41c43293fb2f5f85946e4ac7db14ebfb57098f8dd20987` |

## Read visibility in failed find runs

1674 reads across 39 distinct recordings. The comparison uses the forwarded request that elicited each read. Request numbers start at one. The archive includes one line per call in `read-visibility.csv`.

A means every returned byte was still visible. B means the full range had been shown before and some or all of it had left the prompt. C means at least one byte was new for that file version. The comparison combines adjacent and overlapping read_file pages. Search previews and unversioned quotations do not establish page coverage.

Of 664 reads in B, 543 prompts contained a removal notice. In 414 cases a removed tool result could be matched by call ID to an overlapping page of the same version. A missing page alone does not identify the cause. Of 577 reads in A, 219 used arguments absent from earlier reads in that recording. These counts alone cannot predict the effect of changing the window.

The first 18 failures contained 655 reads. Of 227 visible reads, 45 matched a page exactly, 178 were proper subsets and four needed overlapping pages. Later arrivals are included below.

The offline projection counts only reads whose earlier sources survive in the next saved prompt. Intervening calls and history cuts preserve the count. Each edit call starts a new count. The third qualifying read predicts one reminder on the next request. These are fixed transcripts, so later requests are conditional. This projection measures the additional rule independently of the existing consecutive-round guard.

The new rule reached the threshold in 34 of 39 failed runs. It has no authority to end a task.

| Task | Same | Smaller | Combined | B | C | Visible in next request | Runs reaching three |
|---|---:|---:|---:|---:|---:|---:|---:|
| boundary-find | 25 | 262 | 9 | 131 | 117 | 254 | 9/9 |
| carriage-find | 62 | 55 | 3 | 87 | 78 | 98 | 12/12 |
| last_line-find | 11 | 45 | 1 | 146 | 66 | 44 | 6/6 |
| range-find | 21 | 81 | 2 | 300 | 166 | 93 | 7/12 |

| Host | Series | Task | API | Value | Same | Smaller | Combined | B | C | Unknown | Predicted request numbers |
|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| Windows-PowerShell | 2 | carriage-find | messages | 901 | 1 | 2 | 0 | 0 | 3 | 0 | 8 |
| Windows-PowerShell | 2 | boundary-find | messages | 901 | 3 | 3 | 0 | 0 | 2 | 0 | 6 |
| Windows-PowerShell | 2 | range-find | messages | 901 | 0 | 2 | 0 | 39 | 14 | 0 | — |
| Debian-CUDA | 2 | carriage-find | messages | 901 | 5 | 1 | 0 | 0 | 3 | 0 | 8 |
| Debian-CUDA | 2 | range-find | messages | 901 | 2 | 3 | 0 | 5 | 7 | 0 | 19 |
| Debian-CUDA | 2 | last_line-find | messages | 901 | 4 | 10 | 1 | 8 | 12 | 0 | 18 |
| ASRock | 2 | boundary-find | messages | 901 | 0 | 4 | 0 | 4 | 4 | 0 | 13 |
| ASRock | 2 | range-find | messages | 901 | 0 | 1 | 0 | 10 | 8 | 0 | — |
| Windows-PowerShell | 3 | boundary-find | messages | 901 | 4 | 58 | 1 | 28 | 34 | 0 | 6, 23, 44, 63, 80, 103, 124, 149 |
| Windows-PowerShell | 3 | range-find | messages | 901 | 0 | 2 | 0 | 39 | 14 | 0 | — |
| Windows-PowerShell | 3 | last_line-find | messages | 901 | 4 | 12 | 0 | 40 | 13 | 1 | 14, 66 |
| Debian-CUDA | 4ccc8401 | carriage-find | messages | 901 | 5 | 1 | 0 | 0 | 3 | 0 | 8 |
| Debian-CUDA | 4ccc8401 | boundary-find | messages | 901 | 2 | 15 | 1 | 2 | 10 | 0 | 6, 31 |
| Debian-CUDA | 4ccc8401 | range-find | messages | 901 | 2 | 3 | 0 | 5 | 7 | 0 | 19 |
| Debian-CUDA | 4ccc8401 | last_line-find | messages | 901 | 2 | 10 | 0 | 29 | 17 | 0 | 18 |
| ASRock | 4ccc8401 | carriage-find | messages | 901 | 3 | 4 | 0 | 0 | 3 | 0 | 7 |
| ASRock | 4ccc8401 | boundary-find | messages | 901 | 0 | 4 | 0 | 4 | 4 | 0 | 13 |
| ASRock | 4ccc8401 | range-find | messages | 901 | 0 | 1 | 0 | 10 | 8 | 0 | — |
| ASRock | 4ccc8401 | last_line-find | messages | 901 | 0 | 4 | 0 | 11 | 8 | 0 | 26 |
| Windows-PowerShell | 31424a41 | boundary-find | messages | 901 | 4 | 58 | 1 | 28 | 34 | 0 | 6, 23, 44, 63, 80, 103, 124, 149 |
| Windows-PowerShell | 31424a41 | boundary-find | chat | 902 | 1 | 32 | 1 | 9 | 4 | 0 | 13, 30, 46 |
| ASRock | 31424a41 | carriage-find | chat | 902 | 4 | 0 | 0 | 1 | 4 | 0 | 13 |
| Colab-T4 | 31424a41 | carriage-find | messages | 901 | 8 | 6 | 1 | 19 | 9 | 0 | 14 |
| Windows-PowerShell | 02e25379 | range-find | messages | 901 | 0 | 2 | 0 | 39 | 14 | 0 | — |
| Windows-PowerShell | 02e25379 | carriage-find | chat | 902 | 9 | 12 | 0 | 13 | 7 | 0 | 24, 50 |
| Windows-PowerShell | 02e25379 | range-find | chat | 902 | 12 | 31 | 2 | 48 | 39 | 1 | 43, 88, 172, 187 |
| Debian-CUDA | 02e25379 | range-find | messages | 901 | 1 | 6 | 0 | 19 | 15 | 0 | 19 |
| Debian-CUDA | 02e25379 | range-find | chat | 902 | 0 | 9 | 0 | 27 | 13 | 0 | 37 |
| ASRock | 02e25379 | carriage-find | messages | 901 | 3 | 4 | 0 | 2 | 6 | 0 | 7 |
| ASRock | 02e25379 | carriage-find | chat | 902 | 4 | 0 | 0 | 1 | 4 | 0 | 13 |
| Colab-T4 | 02e25379 | carriage-find | messages | 901 | 8 | 6 | 1 | 19 | 9 | 0 | 14 |
| Colab-T4 | 02e25379 | boundary-find | messages | 901 | 9 | 51 | 2 | 31 | 18 | 0 | 6, 31, 54, 77, 95, 101, 118, 129 |
| Colab-T4 | 02e25379 | last_line-find | messages | 901 | 1 | 5 | 0 | 37 | 10 | 1 | 56 |
| Colab-T4 | 02e25379 | carriage-find | chat | 902 | 4 | 5 | 1 | 11 | 8 | 0 | 21 |
| Colab-T4 | 02e25379 | boundary-find | chat | 902 | 2 | 37 | 3 | 25 | 7 | 1 | 13, 51, 68, 87 |
| Colab-T4 | 02e25379 | range-find | chat | 902 | 3 | 10 | 0 | 24 | 9 | 1 | 14 |
| Colab-T4 | 02e25379 | last_line-find | chat | 902 | 0 | 4 | 0 | 21 | 6 | 0 | 14 |
| Windows-PowerShell | f2b62b6f | range-find | chat | 902 | 1 | 11 | 0 | 35 | 18 | 0 | 43 |
| Debian-CUDA | f2b62b6f | carriage-find | messages | 901 | 8 | 14 | 0 | 21 | 19 | 1 | 8, 26, 43, 70 |

The table excludes interruptions, reduced profiles and repairs that passed the named test. Duet reported exact repeats on 31424a41 for carriage-find Chat 902 (9/28), Chat 904 (1/13), Messages 901 (15/33) and boundary-find Chat 902 (32/64). Those counts cannot establish visibility without the forwarded requests. The comparison for #556 includes only runs with a recorded reminder.

<details><summary>Request numbers per read, by class</summary>

**Windows-PowerShell · 2 · carriage-find · messages 901**

- exact · 7
- smaller · 4, 6
- C · 1, 2, 3

**Windows-PowerShell · 2 · boundary-find · messages 901**

- exact · 6, 8, 9
- smaller · 3, 4, 5
- C · 1, 2

**Windows-PowerShell · 2 · range-find · messages 901**

- smaller · 14, 21
- B · 8, 10, 11, 12, 15, 16, 17, 20, 22, 23, 24, 25, 26, 27, 28, 29, 32, 35, 37, 38, 40, 41, 43, 44, 48, 49, 51, 52, 53, 54, 55, 56, 58, 59, 60, 61, 62, 63, 64
- C · 1, 2, 4, 5, 6, 7, 13, 18, 31, 33, 34, 36, 42, 45

**Debian-CUDA · 2 · carriage-find · messages 901**

- exact · 6, 7, 8, 9, 10
- smaller · 4
- C · 1, 2, 3

**Debian-CUDA · 2 · range-find · messages 901**

- exact · 19, 20
- smaller · 15, 16, 18
- B · 6, 9, 10, 13, 14
- C · 1, 2, 3, 5, 7, 8, 12

**Debian-CUDA · 2 · last_line-find · messages 901**

- exact · 20, 46, 50, 51
- smaller · 14, 16, 17, 18, 25, 26, 27, 28, 33, 40
- combined · 42
- B · 12, 15, 19, 22, 23, 32, 38, 49
- C · 1, 3, 4, 6, 7, 8, 9, 10, 13, 30, 35, 44

**ASRock · 2 · boundary-find · messages 901**

- smaller · 7, 8, 12, 13
- B · 6, 10, 11, 15
- C · 1, 2, 3, 4

**ASRock · 2 · range-find · messages 901**

- smaller · 16
- B · 7, 11, 12, 13, 14, 15, 19, 20, 21, 22
- C · 1, 2, 3, 5, 6, 8, 9, 10

**Windows-PowerShell · 3 · boundary-find · messages 901**

- exact · 6, 8, 9, 80
- smaller · 3, 4, 5, 10, 11, 17, 21, 22, 24, 26, 28, 29, 30, 39, 40, 41, 43, 55, 56, 62, 63, 64, 65, 67, 68, 77, 78, 79, 81, 87, 89, 90, 98, 99, 102, 103, 104, 106, 107, 117, 120, 121, 123, 124, 126, 127, 129, 130, 135, 136, 137, 144, 147, 148, 149, 155, 156, 157
- combined · 76
- B · 13, 25, 27, 31, 33, 42, 44, 46, 47, 48, 60, 61, 66, 69, 71, 86, 88, 91, 122, 131, 132, 134, 138, 140, 142, 146, 150, 154
- C · 1, 2, 16, 19, 20, 36, 37, 38, 50, 52, 53, 54, 58, 74, 75, 82, 83, 84, 94, 95, 96, 97, 101, 109, 110, 112, 114, 115, 119, 125, 128, 151, 152, 153

**Windows-PowerShell · 3 · range-find · messages 901**

- smaller · 14, 21
- B · 8, 10, 11, 12, 15, 16, 17, 20, 22, 23, 24, 25, 26, 27, 28, 29, 32, 35, 37, 38, 40, 41, 43, 44, 48, 49, 51, 52, 53, 54, 55, 56, 58, 59, 60, 61, 62, 63, 64
- C · 1, 2, 4, 5, 6, 7, 13, 18, 31, 33, 34, 36, 42, 45

**Windows-PowerShell · 3 · last_line-find · messages 901**

- exact · 14, 18, 26, 34
- smaller · 8, 10, 13, 15, 16, 49, 57, 65, 73, 81, 89, 97
- B · 12, 19, 20, 25, 36, 38, 40, 41, 46, 48, 52, 53, 54, 55, 56, 60, 61, 62, 63, 64, 68, 69, 70, 71, 72, 76, 77, 78, 79, 80, 84, 85, 86, 87, 88, 92, 93, 94, 95, 96
- C · 1, 3, 4, 6, 7, 11, 23, 27, 31, 35, 44, 45, 47
- unknown · 98

**Debian-CUDA · 4ccc8401 · carriage-find · messages 901**

- exact · 6, 7, 8, 9, 10
- smaller · 4
- C · 1, 2, 3

**Debian-CUDA · 4ccc8401 · boundary-find · messages 901**

- exact · 3, 8
- smaller · 4, 5, 6, 11, 12, 14, 15, 24, 25, 28, 29, 30, 34, 37, 38
- combined · 13
- B · 26, 35
- C · 1, 2, 9, 10, 18, 19, 21, 22, 23, 32

**Debian-CUDA · 4ccc8401 · range-find · messages 901**

- exact · 19, 20
- smaller · 15, 16, 18
- B · 6, 9, 10, 13, 14
- C · 1, 2, 3, 5, 7, 8, 12

**Debian-CUDA · 4ccc8401 · last_line-find · messages 901**

- exact · 20, 65
- smaller · 14, 16, 17, 18, 25, 26, 27, 28, 33, 57
- B · 12, 15, 19, 22, 23, 32, 39, 40, 41, 43, 45, 46, 48, 50, 51, 53, 54, 55, 56, 61, 62, 63, 64, 68, 69, 70, 72, 73, 74
- C · 1, 3, 4, 6, 7, 8, 9, 10, 13, 30, 35, 36, 42, 47, 52, 59, 66

**ASRock · 4ccc8401 · carriage-find · messages 901**

- exact · 8, 10, 11
- smaller · 4, 5, 6, 9
- C · 1, 2, 3

**ASRock · 4ccc8401 · boundary-find · messages 901**

- smaller · 7, 8, 12, 13
- B · 6, 10, 11, 15
- C · 1, 2, 3, 4

**ASRock · 4ccc8401 · range-find · messages 901**

- smaller · 16
- B · 7, 11, 12, 13, 14, 15, 19, 20, 21, 22
- C · 1, 2, 3, 5, 6, 8, 9, 10

**ASRock · 4ccc8401 · last_line-find · messages 901**

- smaller · 11, 19, 20, 25
- B · 10, 12, 13, 15, 16, 17, 21, 23, 24, 26, 27
- C · 1, 3, 4, 6, 7, 8, 9, 18

**Windows-PowerShell · 31424a41 · boundary-find · messages 901**

- exact · 6, 8, 9, 80
- smaller · 3, 4, 5, 10, 11, 17, 21, 22, 24, 26, 28, 29, 30, 39, 40, 41, 43, 55, 56, 62, 63, 64, 65, 67, 68, 77, 78, 79, 81, 87, 89, 90, 98, 99, 102, 103, 104, 106, 107, 117, 120, 121, 123, 124, 126, 127, 129, 130, 135, 136, 137, 144, 147, 148, 149, 155, 156, 157
- combined · 76
- B · 13, 25, 27, 31, 33, 42, 44, 46, 47, 48, 60, 61, 66, 69, 71, 86, 88, 91, 122, 131, 132, 134, 138, 140, 142, 146, 150, 154
- C · 1, 2, 16, 19, 20, 36, 37, 38, 50, 52, 53, 54, 58, 74, 75, 82, 83, 84, 94, 95, 96, 97, 101, 109, 110, 112, 114, 115, 119, 125, 128, 151, 152, 153

**Windows-PowerShell · 31424a41 · boundary-find · chat 902**

- exact · 46
- smaller · 5, 6, 12, 13, 14, 15, 16, 17, 18, 19, 27, 28, 29, 31, 32, 33, 34, 37, 38, 39, 41, 42, 43, 45, 47, 49, 51, 52, 53, 54, 55, 56
- combined · 4
- B · 7, 9, 10, 20, 26, 30, 36, 44, 50
- C · 1, 2, 3, 23

**ASRock · 31424a41 · carriage-find · chat 902**

- exact · 10, 11, 12, 13
- B · 9
- C · 1, 2, 7, 8

**Colab-T4 · 31424a41 · carriage-find · messages 901**

- exact · 9, 13, 20, 33, 42, 43, 63, 64
- smaller · 10, 12, 25, 26, 28, 50
- combined · 21
- B · 11, 17, 19, 27, 32, 34, 35, 41, 45, 48, 49, 51, 53, 55, 56, 58, 59, 61, 62
- C · 1, 2, 3, 18, 23, 24, 37, 38, 40

**Windows-PowerShell · 02e25379 · range-find · messages 901**

- smaller · 14, 21
- B · 8, 10, 11, 12, 15, 16, 17, 20, 22, 23, 24, 25, 26, 27, 28, 29, 32, 35, 37, 38, 40, 41, 43, 44, 48, 49, 51, 52, 53, 54, 55, 56, 58, 59, 60, 61, 62, 63, 64
- C · 1, 2, 4, 5, 6, 7, 13, 18, 31, 33, 34, 36, 42, 45

**Windows-PowerShell · 02e25379 · carriage-find · chat 902**

- exact · 14, 16, 17, 32, 33, 41, 50, 53, 54
- smaller · 11, 19, 22, 23, 25, 29, 30, 40, 46, 49, 51, 52
- B · 7, 9, 10, 12, 13, 20, 21, 27, 35, 37, 43, 47, 48
- C · 1, 2, 4, 5, 38, 39, 42

**Windows-PowerShell · 02e25379 · range-find · chat 902**

- exact · 68, 69, 83, 85, 86, 87, 122, 134, 185, 186, 187, 188
- smaller · 7, 8, 12, 27, 34, 42, 44, 59, 60, 61, 102, 105, 109, 121, 126, 131, 137, 142, 143, 146, 147, 154, 155, 165, 169, 171, 173, 174, 177, 179, 184
- combined · 97, 110
- B · 9, 10, 11, 15, 19, 22, 25, 26, 29, 30, 31, 32, 33, 36, 37, 40, 41, 45, 46, 47, 48, 50, 51, 52, 53, 55, 56, 58, 63, 64, 65, 66, 71, 72, 73, 74, 76, 77, 78, 79, 81, 101, 106, 107, 129, 140, 157, 158
- C · 1, 2, 3, 4, 5, 6, 13, 18, 21, 23, 24, 38, 43, 57, 67, 90, 93, 94, 95, 96, 98, 112, 113, 114, 116, 118, 119, 124, 150, 151, 152, 160, 162, 163, 166, 168, 170, 175, 183
- unknown · 181

**Debian-CUDA · 02e25379 · range-find · messages 901**

- exact · 19
- smaller · 15, 16, 18, 21, 22, 49
- B · 6, 9, 10, 13, 14, 23, 25, 28, 32, 33, 35, 38, 39, 44, 46, 47, 48, 52, 54
- C · 1, 2, 3, 5, 7, 8, 12, 20, 29, 31, 36, 40, 41, 42, 43

**Debian-CUDA · 02e25379 · range-find · chat 902**

- smaller · 5, 12, 23, 36, 37, 48, 49, 50, 60
- B · 10, 14, 15, 16, 18, 19, 21, 24, 25, 26, 27, 28, 30, 31, 32, 33, 34, 39, 40, 41, 42, 43, 45, 46, 51, 54, 55
- C · 1, 2, 3, 4, 6, 8, 9, 11, 17, 20, 35, 56, 58

**ASRock · 02e25379 · carriage-find · messages 901**

- exact · 8, 10, 11
- smaller · 4, 5, 6, 9
- B · 14, 15
- C · 1, 2, 3, 16, 18, 20

**ASRock · 02e25379 · carriage-find · chat 902**

- exact · 10, 11, 12, 13
- B · 9
- C · 1, 2, 7, 8

**Colab-T4 · 02e25379 · carriage-find · messages 901**

- exact · 9, 13, 20, 33, 42, 43, 63, 64
- smaller · 10, 12, 25, 26, 28, 50
- combined · 21
- B · 11, 17, 19, 27, 32, 34, 35, 41, 45, 48, 49, 51, 53, 55, 56, 58, 59, 61, 62
- C · 1, 2, 3, 18, 23, 24, 37, 38, 40

**Colab-T4 · 02e25379 · boundary-find · messages 901**

- exact · 7, 29, 77, 94, 106, 117, 118, 120, 146
- smaller · 3, 4, 5, 8, 11, 17, 18, 19, 21, 28, 30, 32, 34, 38, 40, 41, 42, 43, 45, 46, 50, 52, 53, 62, 64, 73, 74, 76, 78, 89, 94, 95, 97, 98, 100, 101, 104, 107, 109, 112, 113, 121, 125, 126, 128, 129, 131, 133, 134, 145, 147
- combined · 39, 90
- B · 14, 15, 16, 36, 47, 49, 51, 61, 63, 65, 67, 80, 82, 87, 88, 92, 99, 103, 110, 115, 116, 123, 124, 132, 135, 137, 138, 140, 143, 149, 150
- C · 1, 2, 10, 13, 26, 27, 33, 35, 37, 55, 56, 58, 59, 60, 70, 71, 84, 127

**Colab-T4 · 02e25379 · last_line-find · messages 901**

- exact · 55
- smaller · 10, 11, 54, 58, 60
- B · 9, 12, 13, 16, 17, 19, 20, 21, 22, 24, 26, 27, 28, 29, 30, 31, 32, 34, 37, 38, 39, 40, 42, 43, 44, 45, 46, 47, 49, 50, 52, 53, 56, 57, 61, 62, 64
- C · 1, 3, 4, 5, 6, 7, 15, 33, 35, 36
- unknown · 65

**Colab-T4 · 02e25379 · carriage-find · chat 902**

- exact · 20, 29, 31, 35
- smaller · 18, 19, 21, 27, 30
- combined · 26
- B · 11, 14, 15, 16, 17, 23, 24, 25, 36, 37, 39
- C · 1, 2, 9, 10, 12, 33, 34, 38

**Colab-T4 · 02e25379 · boundary-find · chat 902**

- exact · 17, 86
- smaller · 6, 7, 12, 13, 15, 17, 21, 22, 23, 26, 28, 38, 39, 47, 49, 50, 53, 54, 55, 56, 59, 60, 63, 65, 67, 68, 71, 73, 74, 75, 78, 79, 80, 84, 85, 88, 89
- combined · 4, 20, 36
- B · 5, 9, 14, 18, 19, 24, 29, 30, 31, 33, 34, 35, 37, 41, 46, 48, 52, 58, 61, 66, 70, 72, 77, 83, 90
- C · 1, 2, 3, 43, 44, 64, 87
- unknown · 82

**Colab-T4 · 02e25379 · range-find · chat 902**

- exact · 52, 55, 62
- smaller · 11, 12, 13, 14, 23, 28, 37, 40, 47, 49
- B · 15, 16, 17, 18, 19, 20, 21, 22, 25, 26, 27, 29, 31, 33, 35, 41, 43, 45, 50, 53, 56, 58, 60, 63
- C · 1, 2, 3, 5, 6, 8, 9, 10, 38
- unknown · 65

**Colab-T4 · 02e25379 · last_line-find · chat 902**

- smaller · 8, 9, 10, 13
- B · 7, 11, 12, 14, 15, 16, 18, 19, 21, 22, 23, 24, 26, 27, 28, 29, 31, 32, 33, 34, 35
- C · 1, 2, 3, 4, 6, 17

**Windows-PowerShell · f2b62b6f · range-find · chat 902**

- exact · 44
- smaller · 7, 8, 12, 27, 34, 42, 59, 60, 61, 63, 64
- B · 9, 10, 11, 15, 19, 22, 25, 26, 29, 30, 31, 32, 33, 36, 37, 40, 41, 46, 48, 49, 51, 52, 53, 54, 56, 57, 58, 65, 66, 67, 69, 74, 79, 80, 81
- C · 1, 2, 3, 4, 5, 6, 13, 18, 21, 23, 24, 38, 43, 45, 72, 75, 76, 77

**Debian-CUDA · f2b62b6f · carriage-find · messages 901**

- exact · 6, 7, 12, 19, 23, 44, 46, 47
- smaller · 4, 25, 31, 37, 38, 42, 43, 45, 48, 49, 67, 68, 69, 70
- B · 15, 16, 17, 21, 22, 34, 36, 40, 41, 51, 53, 55, 60, 62, 63, 65, 66, 72, 78, 81, 82
- C · 1, 2, 3, 10, 11, 13, 24, 27, 29, 30, 33, 35, 56, 57, 59, 61, 74, 75, 80
- unknown · 83

</details>

## Passing controls for the visible reread reminder

Offline replay of saved requests and replies through 11:23 AEDT, 31 December. Each request number starts at one. A read counts only if earlier deliveries of the same file version still cover its range in the next request. The third such read since an edit triggers a single reminder. The projection preserves the recorded replies, so it measures timing only.

| Control | Recordings | Would receive a reminder | Requests before the accepted edit |
| --- | ---: | ---: | --- |
| Exact six renames | 72 | 0 | — |
| Verified long sample | 14 | 0 | — |
| Given repair | 29 | 2 | 0 for both |
| Windows carriage-find Messages 901 | 1 | 1 | 15 |
| T4 range-find Messages 901 | 1 | 0 | — |

Both given repairs were ASRock last_line Messages 901. Each would receive the reminder and make the edit on request 5. Windows carriage-find would receive it on request 8 and edit on request 23. Request 8 held lines 243–292. The later read of 240–259 included three lines absent from request 8. All six later reads of absent ranges revisited previously delivered text. The trace leaves open whether the model needed that context. Both find repairs in the table passed the named test and differed from the target file.

Duet supplied a separate replay of carriage-find Chat 904 on 31424a41. Rereads at requests 5, 6 and 8 would trigger the reminder on request 8, six requests before the patch on request 14. Every later read stayed within lines 243–292, visible since request 7. The named test passed with a different file. The local counts exclude this external replay. Three partial reference exports lack files needed for verification and are excluded. Windows range-find Messages 901 remains below the threshold.


The repeated start in #553 comes from the Messages server stream in `to_json_anthropic_stream`. Chat has no such event and no saved Chat stream showed one.

The offline audit found a literal expected line without a leading plus in 46 of 527 refused patches with recorded bodies. Six of 421 came from boundary-given. The remaining 40 were among 106 refusals in the separate #500 sample. Hunk mismatches were more frequent.
