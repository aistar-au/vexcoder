# Wattle receipts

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




See [individual failures and original manifests](wattle.md). Cloud 2 reported a wrong completion on boundary-find, Messages 901, `4ccc8401`. Count it as failed. The comparison client `461f4742` has a separate earlier wrong completion.

<!-- end wattle -->
# Hourly run results

Sydney time. Each update includes newly received records. The first includes the available results from tonight. A dash marks an unavailable or inapplicable field. Cloud rows use the operator reports. ASRock lists the counter build based on 413f7f0a. GPU results measure accuracy separately.

## 2026-12-31 23:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40, Windows · 461f4742 · boundary · Messages · 901 · 4096 · warm · task-edit/1/tx_6_0001 · Manifest SHA-256 ed859fd318782947e68736bd3a2fc2653c268a201c49455d7545fb7b89c6db94, Windows · 461f4742 · range · Messages · 901 · 4096 · warm · task-edit/1/tx_13_0001 · Manifest SHA-256 36d4d91ea6e5e496dc7ea38afd41daac46d34648c704c38a778f8ef40240f2cc

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 63 | 5 | 98 | 60 |
| Debian #510 | 0 | 10 | 10 | 60 | 0 |
| ASRock (current queue) | 0 | 6 | 0 | 10 | 0 |
| Colab (current queue) | 85 | 13 | 0 | 558 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 11 | 2 | 7 | 0 |
| 4096 cold control R2 | 0 | 7 | 0 | 13 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 2 | 0 | 18 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 12 | 4 | 0 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T12:04:03Z — 175.55 units last observed at 23:07 Sydney.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | 461f4742 | boundary | Messages | 901 | 4096 | warm | failed | Incorrect work reported complete · task-edit/1/tx_6_0001 | — | — | yes <!-- run 026b5ca51dcfefde4c90e347 --> |
| Windows | 461f4742 | range | Messages | 901 | 4096 | warm | failed | Incorrect work reported complete · task-edit/1/tx_13_0001 | 3.74 | 15 | yes <!-- run 85f05b5cab16383caf433cc5 --> |
| Debian | f7a950b5 | range | Chat | 902 | 8192 | warm | not graded | Incomplete recording | — | — | — <!-- run 12ec7882eb9a2234eb59154b --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 3600s | Chat | 704 | 4096 | cold | failed | Task requirements | 31.02 | 25 | no <!-- run 7378fd85586152c2c53e0bfe --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 3600s | Chat | 704 | 4096 | warm | failed | Task requirements | 31.91 | 25 | no <!-- run be19b78ea28ef586959c2c28 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 3600s | Chat | 704 | 4096 | cold | failed | Task requirements | 30.98 | 25 | no <!-- run b8cafe9935ebc7c4a6f812a9 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 3600s | Messages | 704 | 4096 | cold | failed | Task requirements | 30.94 | 25 | no <!-- run e58112bae5eeb130ebfb4c3c --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 3600s | Messages | 704 | 4096 | cold | failed | Task requirements | 31.21 | 25 | no <!-- run 75df5994e4f440b25a5827df --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 3600s | Messages | 704 | 4096 | warm | failed | Task requirements | 31.80 | 25 | no <!-- run 2c0878584c2db5982b9f85bd --> |

## 2026-12-31 22:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 61 | 5 | 100 | 60 |
| Debian #510 | 0 | 10 | 9 | 61 | 0 |
| ASRock (current queue) | 0 | 0 | 0 | 16 | 0 |
| Colab (current queue) | 52 | 7 | 0 | 597 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 11 | 2 | 7 | 0 |
| 4096 cold control R2 | 0 | 7 | 0 | 13 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 12 | 3 | 1 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T11:36:17Z — 176.21 units last observed at 22:36 Sydney.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | 461f4742 | boundary | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.31 | 4 | no <!-- run 20c859e9ff12e8f968a888f9 --> |
| Windows | 461f4742 | boundary | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.61 | 4 | no <!-- run bd6a87ed842a1b3cf8782563 --> |
| Windows | 461f4742 | boundary | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.37 | 4 | no <!-- run b03ee1351cf709abc18263ec --> |
| Windows | 461f4742 | boundary | Chat | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.54 | 4 | no <!-- run cbd05fb7ff5b5cb73d567c68 --> |
| Windows | 461f4742 | range | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.03 | 22 | no <!-- run 798d9f9dd6ba1f79362c6fee --> |
| Windows | 461f4742 | range | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_9_0001 | 2.61 | 9 | no <!-- run b2640aea3fd30e3b38746468 --> |
| Windows | 461f4742 | range | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.01 | 22 | no <!-- run 5bd45fc5b7327cd150b7723e --> |
| Windows | 461f4742 | boundary R2 | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.36 | 4 | no <!-- run 011f5ff4882f2e00e18581b8 --> |
| Windows | 461f4742 | boundary R2 | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.49 | 4 | no <!-- run fd76d00bcc47c6c3e5e875b0 --> |
| Windows | 461f4742 | boundary R2 | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.35 | 4 | no <!-- run 02267e3e63d843498f32c023 --> |
| Windows | 461f4742 | boundary R2 | Chat | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.58 | 4 | no <!-- run 1292fb438aac607344e1c965 --> |
| Windows | 461f4742 | range R2 | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.16 | 22 | no <!-- run 5b75c2750a0b00f904689e2c --> |
| Windows | 461f4742 | range R2 | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_9_0001 | 2.73 | 9 | no <!-- run eb1fe586507c06509e5dbabf --> |
| Windows | 461f4742 | range R2 | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.17 | 22 | no <!-- run d51a16f60dc13f6272d96daf --> |
| Debian | f7a950b5 | last_line | Messages | 901 | 8192 | warm | failed | edit refused (stream error) · task-edit/1/tx_6_0001 | 15.11 | 13 | no <!-- run d3c928d2210eaca80b88ff3b --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 recovery 1800s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 30.05 | 25 | — <!-- run ea9ac919484050bfed1a48db --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 recovery 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.14 | 25 | — <!-- run dfcb623c2ef6d25284d46d42 --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 recovery 1800s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 30.24 | 25 | — <!-- run 1c53d71bae181bf57447b0eb --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 recovery 1800s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 30.10 | 24 | — <!-- run 3db4e3f67c8cfcf09703fed7 --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 recovery 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.16 | 24 | — <!-- run 82f6a5395bdaae7c60f3313a --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 recovery 1800s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 30.25 | 24 | — <!-- run 0b78ca024008c6ca50927e81 --> |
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
| ASRock | b36c2be9 | carriage-given | Messages | 5101 | 4096 | cold | test passes, not exact | test passes, not exact | 5.0 | 5 | no <!-- run 387e4cef3dbe90f0347c0422 --> |
| Debian P1 | b36c2be9 | carriage-find | Messages | 2901 | 4096 | cold | failed | file unchanged | 20.8 | 39 | no <!-- run 4d7f8e8940a0ecfb516037af --> |
| Colab T4 GPU P1 | b36c2be9 | last_line-find | Chat | 3902 | 4096 | cold | test passes, not exact | See verified record | 2.1 | 42 | no <!-- run 6e5f844575d465765062d1be --> |
| Colab T4 GPU P1 | b36c2be9 | range-find | Messages | 3901 | 4096 | cold | failed | wrong change · task-edit/1/tx_49_0001 | 2.2 | 55 | no <!-- run 72c549dc42da83d3226ab650 --> |
| Windows | 7ac82a36 | Six renames | Chat | 8102 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 8e83e0cbeeae32677077ed9b --> |
| Windows | 7ac82a36 | Six renames | Messages | 8101 | 4096 | cold | passed | — | 3.3 | 21 | no <!-- run 49c02eee64f41b82fbcaa5f4 --> |
| Windows | 7ac82a36 | carriage-given | Messages | 8105 | 4096 | cold | test passes, not exact | See verified record | 1.4 | 4 | no <!-- run 58b2419cc11d679e79725106 --> |
| Windows | 7ac82a36 | boundary-given | Messages | 8103 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.4 | 3 | no <!-- run 0bc2f3cc7356e9df1ab923d6 --> |
| Windows | 7ac82a36 | range-given | Chat | 8104 | 4096 | cold | passed | See verified record | 1.5 | 5 | no <!-- run b24cb750fd5377b680764dc5 --> |
| Windows | 7ac82a36 | range-find | Messages | 8107 | 4096 | cold | test passes, not exact | See verified record | 10.7 | 56 | no <!-- run a66dc4b8aa3a84799af83f54 --> |
| Windows | 7ac82a36 | last_line-given | Chat | 8106 | 4096 | cold | passed | See verified record | 1.3 | 3 | no <!-- run 1ae682346d985d9170fa59de --> |

## 2026-12-31 20:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 9 | 62 | 0 |
| ASRock (current queue) | 144 | 80 | 14 | 2 | 0 |
| Colab (current queue) | 0 | 0 | 0 | 2 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 3 | 2 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T09:35:57Z — 179.39 units last observed at 20:08 Sydney.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| ASRock | 5a1d30a9 | guided R1 readers 1 recovery 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.04 | 25 | — <!-- run 40795203b1b1735d1ed82f31 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 recovery 1800s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 30.23 | 25 | — <!-- run 6ec51a22bffb2417703c2ffc --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 recovery 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.10 | 25 | — <!-- run 0391e6f3c03be15751629760 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 recovery 1800s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 30.12 | 25 | — <!-- run 1f52528c3a7de679c3fd6d4c --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 recovery 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.08 | 25 | — <!-- run 4ac3cb5c398c77bc96382369 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 1 1800s | Chat | 705 | 4096 | cold | failed | Task requirements | 18.28 | 21 | no <!-- run 7b494a761f646951db0f8983 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 1 1800s | Chat | 705 | 4096 | warm | failed | Task requirements | 17.86 | 21 | no <!-- run 5cb29e3d96ca290e18f59f24 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 2 1800s | Chat | 705 | 4096 | cold | failed | Task requirements | 18.22 | 21 | no <!-- run 7af2b3e82d14e4eaaa51a106 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 2 1800s | Chat | 705 | 4096 | warm | failed | Task requirements | 17.82 | 21 | no <!-- run 1db61f74c4a81e6a4a132b1a --> |
| ASRock | 5a1d30a9 | supplied R2 readers 1 1800s | Chat | 706 | 4096 | cold | failed | Task requirements | 11.24 | 3 | no <!-- run 915e960c1bbf86435b0349d4 --> |
| ASRock | 5a1d30a9 | supplied R2 readers 1 1800s | Chat | 706 | 4096 | warm | failed | Task requirements | 1.34 | 3 | no <!-- run 4700d95d2195dbddcfafc1dd --> |
| ASRock | 5a1d30a9 | supplied R2 readers 2 1800s | Chat | 706 | 4096 | cold | failed | Task requirements | 11.20 | 3 | no <!-- run 2d1509091f1f5fe6d548af8f --> |
| ASRock | 5a1d30a9 | supplied R2 readers 2 1800s | Chat | 706 | 4096 | warm | failed | Task requirements | 1.33 | 3 | no <!-- run 49a0d98ee6b9db5ea6fc7f4d --> |
| ASRock | 5a1d30a9 | control R2 readers 1 1800s | Chat | 711 | 4096 | cold | passed | — | 6.91 | 6 | no <!-- run cc2fc3e5ed7f1645c18e0ba0 --> |
| ASRock | 5a1d30a9 | control R2 readers 1 1800s | Chat | 711 | 4096 | warm | passed | — | 5.55 | 6 | no <!-- run 6172aa7018f77e526c9974bc --> |
| ASRock | 5a1d30a9 | control R2 readers 2 1800s | Chat | 711 | 4096 | cold | passed | — | 6.86 | 6 | no <!-- run 21e68d568813d92599542bd9 --> |
| ASRock | 5a1d30a9 | control R2 readers 2 1800s | Chat | 711 | 4096 | warm | passed | — | 5.52 | 6 | no <!-- run e4d3d5352690d7ae733438dd --> |
| ASRock | 5a1d30a9 | rust R2 readers 1 1800s | Chat | 712 | 4096 | cold | passed | — | 8.05 | 11 | no <!-- run 31083e9e08e6895292f088c7 --> |
| ASRock | 5a1d30a9 | rust R2 readers 1 1800s | Chat | 712 | 4096 | warm | passed | — | 3.14 | 6 | no <!-- run 012366f5ba82c673b75391a5 --> |
| ASRock | 5a1d30a9 | rust R2 readers 2 1800s | Chat | 712 | 4096 | cold | passed | — | 8.09 | 11 | no <!-- run 76b290b9b8eef10666f8d794 --> |
| ASRock | 5a1d30a9 | rust R2 readers 2 1800s | Chat | 712 | 4096 | warm | passed | — | 3.16 | 6 | no <!-- run 54e6d16ebe1871eedf15ffd8 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 1 1800s | Chat | 713 | 4096 | cold | passed | — | 4.68 | 8 | no <!-- run 9cde319b4604d15adcdf6e75 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 1 1800s | Chat | 713 | 4096 | warm | passed | — | 6.63 | 12 | no <!-- run 8ce8a3147d95d6fdcf42a4bc --> |
| ASRock | 5a1d30a9 | repeated R2 readers 2 1800s | Chat | 713 | 4096 | cold | passed | — | 4.69 | 8 | no <!-- run cc418c140dbeb7c18a8bd692 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 2 1800s | Chat | 713 | 4096 | warm | passed | — | 6.67 | 12 | no <!-- run 97ab482f81ccf800c3aaea37 --> |
| ASRock | 5a1d30a9 | tabs R2 readers 1 1800s | Chat | 714 | 4096 | cold | passed | — | 3.55 | 7 | no <!-- run 1d8c58bf49a52a251a493c99 --> |
| ASRock | 5a1d30a9 | tabs R2 readers 1 1800s | Chat | 714 | 4096 | warm | passed | — | 2.07 | 6 | no <!-- run bed4f7b64d154f20d8530e70 --> |
| ASRock | 5a1d30a9 | tabs R2 readers 2 1800s | Chat | 714 | 4096 | cold | passed | — | 3.54 | 7 | no <!-- run 4eaa6c65290fcfa20473852b --> |
| ASRock | 5a1d30a9 | tabs R2 readers 2 1800s | Chat | 714 | 4096 | warm | passed | — | 2.08 | 6 | no <!-- run be92ab0e98b52e94bec28942 --> |
| ASRock | 5a1d30a9 | crlf R2 readers 1 1800s | Chat | 715 | 4096 | cold | passed | — | 3.90 | 7 | no <!-- run 827619449054425619a2f3fb --> |
| ASRock | 5a1d30a9 | crlf R2 readers 1 1800s | Chat | 715 | 4096 | warm | passed | — | 3.60 | 8 | no <!-- run 07ff8ec05880f667b17438eb --> |
| ASRock | 5a1d30a9 | crlf R2 readers 2 1800s | Chat | 715 | 4096 | cold | passed | — | 3.91 | 7 | no <!-- run 9d254a894f00a55204a4efb5 --> |
| ASRock | 5a1d30a9 | crlf R2 readers 2 1800s | Chat | 715 | 4096 | warm | passed | — | 3.61 | 8 | no <!-- run ec179a6f3551468dc90d1d78 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 1 1800s | Chat | 716 | 4096 | cold | passed | — | 3.81 | 8 | no <!-- run 138a23ac18aa0932b7162dd3 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 1 1800s | Chat | 716 | 4096 | warm | passed | — | 1.98 | 6 | no <!-- run d0c3851da03d268b44238c61 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 2 1800s | Chat | 716 | 4096 | cold | passed | — | 3.81 | 8 | no <!-- run 0313528f454d1eae6e31bae9 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 2 1800s | Chat | 716 | 4096 | warm | passed | — | 1.98 | 6 | no <!-- run 27eb5fe8ea297caf1c445a92 --> |
| ASRock | 5a1d30a9 | cancel R2 readers 1 1800s | Chat | 717 | 4096 | cold | passed | — | 2.09 | 3 | — <!-- run e79acab9da10f49388b79242 --> |
| ASRock | 5a1d30a9 | cancel R2 readers 1 1800s | Chat | 717 | 4096 | warm | passed | — | 1.13 | 3 | — <!-- run ce36de72fdb96e2ab4a833c1 --> |
| ASRock | 5a1d30a9 | cancel R2 readers 2 1800s | Chat | 717 | 4096 | cold | passed | — | 2.08 | 3 | — <!-- run 7932717ec3ecd2c06a1c3e2c --> |
| ASRock | 5a1d30a9 | cancel R2 readers 2 1800s | Chat | 717 | 4096 | warm | passed | — | 1.12 | 3 | — <!-- run 08443e8e4e20b772255985e2 --> |
| ASRock | 5a1d30a9 | middle R2 readers 1 1800s | Chat | 721 | 4096 | cold | failed | Task requirements | 2.78 | 3 | — <!-- run ef9a32ab9af0c173e6a611e0 --> |
| ASRock | 5a1d30a9 | middle R2 readers 1 1800s | Chat | 721 | 4096 | warm | failed | Task requirements | 12.40 | 12 | — <!-- run d52096ce319b6fe869114224 --> |
| ASRock | 5a1d30a9 | middle R2 readers 2 1800s | Chat | 721 | 4096 | cold | failed | Task requirements | 2.75 | 3 | — <!-- run 5f90e621f5c28efcad14633b --> |
| ASRock | 5a1d30a9 | middle R2 readers 2 1800s | Chat | 721 | 4096 | warm | failed | Task requirements | 12.21 | 12 | — <!-- run 27d3e2b4d9f16fc59324c7ca --> |
| ASRock | 5a1d30a9 | compare R2 readers 1 1800s | Chat | 722 | 4096 | cold | failed | Task requirements | 4.52 | 3 | — <!-- run 11ad65034ea0bb0c61672794 --> |
| ASRock | 5a1d30a9 | compare R2 readers 1 1800s | Chat | 722 | 4096 | warm | failed | Task requirements | 2.82 | 3 | — <!-- run 346ac2d9bf05319a333122af --> |
| ASRock | 5a1d30a9 | compare R2 readers 2 1800s | Chat | 722 | 4096 | cold | failed | Task requirements | 4.53 | 3 | — <!-- run 8fc6e1008319f7fdbca81c89 --> |
| ASRock | 5a1d30a9 | compare R2 readers 2 1800s | Chat | 722 | 4096 | warm | failed | Task requirements | 2.80 | 3 | — <!-- run 68db9ffe8000670554903ee3 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 recovery 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.04 | 25 | — <!-- run 9b47ec7c4b77eae8f756999a --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 recovery 1800s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 30.04 | 24 | — <!-- run 755d87d3eca5b1a3b4f8a253 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 recovery 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.25 | 25 | — <!-- run 71aebaa0ba4e696e348d1d2e --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 recovery 1800s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 30.08 | 24 | — <!-- run d7d21155be888ecb90eff24f --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 recovery 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.03 | 25 | — <!-- run dc6ee2bd80c6183afeace83c --> |
| ASRock | 5a1d30a9 | hunks R2 readers 1 1800s | Messages | 705 | 4096 | cold | failed | Task requirements | 18.76 | 21 | no <!-- run d5036337c2f776b17ceaa4a1 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 1 1800s | Messages | 705 | 4096 | warm | failed | Task requirements | 18.25 | 21 | no <!-- run 03e019f69526c610726a3f08 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 2 1800s | Messages | 705 | 4096 | cold | failed | Task requirements | 18.36 | 21 | no <!-- run 5d03de57bd2ccf7db4ec5387 --> |
| ASRock | 5a1d30a9 | hunks R2 readers 2 1800s | Messages | 705 | 4096 | warm | failed | Task requirements | 17.86 | 21 | no <!-- run 8f9a551c00a328653c46b60d --> |
| ASRock | 5a1d30a9 | supplied R2 readers 1 1800s | Messages | 706 | 4096 | cold | failed | Task requirements | 11.32 | 3 | no <!-- run b168712f149fdcd308b379ab --> |
| ASRock | 5a1d30a9 | supplied R2 readers 1 1800s | Messages | 706 | 4096 | warm | failed | Task requirements | 1.36 | 3 | no <!-- run f382e3c0fb879973bd0ee929 --> |
| ASRock | 5a1d30a9 | supplied R2 readers 2 1800s | Messages | 706 | 4096 | cold | failed | Task requirements | 11.18 | 3 | no <!-- run 64e94a1e39341a4c29e5f735 --> |
| ASRock | 5a1d30a9 | supplied R2 readers 2 1800s | Messages | 706 | 4096 | warm | failed | Task requirements | 1.34 | 3 | no <!-- run 4da5cc7ed7915c095efcd396 --> |
| ASRock | 5a1d30a9 | control R2 readers 1 1800s | Messages | 711 | 4096 | cold | passed | — | 6.88 | 6 | no <!-- run 0d47debdc239eb016b21b7a2 --> |
| ASRock | 5a1d30a9 | control R2 readers 1 1800s | Messages | 711 | 4096 | warm | passed | — | 5.54 | 6 | no <!-- run c8f2bc1281ba769e96fdb086 --> |
| ASRock | 5a1d30a9 | control R2 readers 2 1800s | Messages | 711 | 4096 | cold | passed | — | 6.87 | 6 | no <!-- run 40e910fc9d3bb3bf1f6b1645 --> |
| ASRock | 5a1d30a9 | control R2 readers 2 1800s | Messages | 711 | 4096 | warm | passed | — | 5.49 | 6 | no <!-- run fd6a6501474dbd27a2612ae6 --> |
| ASRock | 5a1d30a9 | rust R2 readers 1 1800s | Messages | 712 | 4096 | cold | passed | — | 8.07 | 11 | no <!-- run b55b3b74faf4de62ac19eac5 --> |
| ASRock | 5a1d30a9 | rust R2 readers 1 1800s | Messages | 712 | 4096 | warm | passed | — | 3.16 | 6 | no <!-- run 354db2f719f434d5e4265961 --> |
| ASRock | 5a1d30a9 | rust R2 readers 2 1800s | Messages | 712 | 4096 | cold | passed | — | 8.09 | 11 | no <!-- run f063a117e23026a14e76c43d --> |
| ASRock | 5a1d30a9 | rust R2 readers 2 1800s | Messages | 712 | 4096 | warm | passed | — | 3.16 | 6 | no <!-- run 3767ef6ad2485bf3068b9a63 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 1 1800s | Messages | 713 | 4096 | cold | passed | — | 4.70 | 8 | no <!-- run 51a1db3881e9cb03dc4e38d1 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 1 1800s | Messages | 713 | 4096 | warm | passed | — | 6.67 | 12 | no <!-- run d2b8a4578c20bcf1ff7a6b21 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 2 1800s | Messages | 713 | 4096 | cold | passed | — | 4.69 | 8 | no <!-- run 400afafbdf409e5fe1a4a667 --> |
| ASRock | 5a1d30a9 | repeated R2 readers 2 1800s | Messages | 713 | 4096 | warm | passed | — | 6.65 | 12 | no <!-- run 67a740acfc04eb2281dbba9b --> |
| ASRock | 5a1d30a9 | tabs R2 readers 1 1800s | Messages | 714 | 4096 | cold | passed | — | 3.59 | 7 | no <!-- run 6095764074cf6def4fb5ce4e --> |
| ASRock | 5a1d30a9 | tabs R2 readers 1 1800s | Messages | 714 | 4096 | warm | passed | — | 2.09 | 6 | no <!-- run 07a15e7d74f089739b7c304d --> |
| ASRock | 5a1d30a9 | tabs R2 readers 2 1800s | Messages | 714 | 4096 | cold | passed | — | 3.55 | 7 | no <!-- run 2eb46fb8b12b0c7c0982c412 --> |
| ASRock | 5a1d30a9 | tabs R2 readers 2 1800s | Messages | 714 | 4096 | warm | passed | — | 2.08 | 6 | no <!-- run 97c2b26a9dbbe8f398657a52 --> |
| ASRock | 5a1d30a9 | crlf R2 readers 1 1800s | Messages | 715 | 4096 | cold | passed | — | 3.90 | 7 | no <!-- run d81cd05f97eb3e0af7a002ee --> |
| ASRock | 5a1d30a9 | crlf R2 readers 1 1800s | Messages | 715 | 4096 | warm | passed | — | 3.60 | 8 | no <!-- run 53b852e2658bd7dbbb3b8697 --> |
| ASRock | 5a1d30a9 | crlf R2 readers 2 1800s | Messages | 715 | 4096 | cold | passed | — | 3.92 | 7 | no <!-- run 9c0c496651182924d3fbd56f --> |
| ASRock | 5a1d30a9 | crlf R2 readers 2 1800s | Messages | 715 | 4096 | warm | passed | — | 3.61 | 8 | no <!-- run 5409a44a644493fb1fe96266 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 1 1800s | Messages | 716 | 4096 | cold | passed | — | 3.84 | 8 | no <!-- run 47b04095a0755e39e03c633d --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 1 1800s | Messages | 716 | 4096 | warm | passed | — | 1.98 | 6 | no <!-- run 90f46cde32b9842736fac61a --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 2 1800s | Messages | 716 | 4096 | cold | passed | — | 3.83 | 8 | no <!-- run aa16cb28e9f83bb85b7e2e70 --> |
| ASRock | 5a1d30a9 | no_final_newline R2 readers 2 1800s | Messages | 716 | 4096 | warm | passed | — | 1.99 | 6 | no <!-- run ce4dde27b89d0d3913b513ff --> |
| ASRock | 5a1d30a9 | cancel R2 readers 1 1800s | Messages | 717 | 4096 | cold | passed | — | 2.10 | 3 | — <!-- run 1586543d177f0bee7bc3f8ee --> |
| ASRock | 5a1d30a9 | cancel R2 readers 1 1800s | Messages | 717 | 4096 | warm | passed | — | 1.14 | 3 | — <!-- run 7a3251a6c7a80f3bb383703e --> |
| ASRock | 5a1d30a9 | cancel R2 readers 2 1800s | Messages | 717 | 4096 | cold | passed | — | 2.10 | 3 | — <!-- run af1101e4f7b236ecbcf8e64e --> |
| ASRock | 5a1d30a9 | cancel R2 readers 2 1800s | Messages | 717 | 4096 | warm | passed | — | 1.13 | 3 | — <!-- run c68b41cf0574ce37851c67c0 --> |
| ASRock | 5a1d30a9 | middle R2 readers 1 1800s | Messages | 721 | 4096 | cold | failed | Task requirements | 2.78 | 3 | — <!-- run 6ed234d99548a1bdac94ef99 --> |
| ASRock | 5a1d30a9 | middle R2 readers 1 1800s | Messages | 721 | 4096 | warm | failed | Task requirements | 12.31 | 12 | — <!-- run cea1797e88995e47a819ad8b --> |
| ASRock | 5a1d30a9 | middle R2 readers 2 1800s | Messages | 721 | 4096 | cold | failed | Task requirements | 2.79 | 3 | — <!-- run 1905af664f4c5d6b76800a17 --> |
| ASRock | 5a1d30a9 | middle R2 readers 2 1800s | Messages | 721 | 4096 | warm | failed | Task requirements | 12.46 | 12 | — <!-- run f66aae2d4f8b787f30f862e6 --> |
| ASRock | 5a1d30a9 | compare R2 readers 1 1800s | Messages | 722 | 4096 | cold | failed | Task requirements | 4.54 | 3 | — <!-- run 20f3ddfd9cca87d8fc7b0bf0 --> |
| ASRock | 5a1d30a9 | compare R2 readers 1 1800s | Messages | 722 | 4096 | warm | failed | Task requirements | 2.81 | 3 | — <!-- run 298a41e0ea98d89d819038a2 --> |
| ASRock | 5a1d30a9 | compare R2 readers 2 1800s | Messages | 722 | 4096 | cold | failed | Task requirements | 4.56 | 3 | — <!-- run fa27e958f2c3916d59d9754f --> |
| ASRock | 5a1d30a9 | compare R2 readers 2 1800s | Messages | 722 | 4096 | warm | failed | Task requirements | 2.87 | 3 | — <!-- run 1f8c883bcd7ad5ab50938b44 --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Chat | 4102 | 4096 | cold | failed | 10 calls, 0 without a result · verification_failed | — | 10 | no <!-- run e1b8a4f71e4fed0ab02616e1 --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Chat | 4104 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 6eb4fec3516803b2eba004fd --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4101 | 4096 | cold | failed | 12 calls, 0 without a result · verification_failed | — | 11 | no <!-- run 1577f27ec063dbbe7fecc8fd --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4103 | 4096 | cold | failed | 15 calls, 0 without a result · verification_failed | — | 13 | no <!-- run ffb45720ff1e7822133d7bcf --> |
| M4 smoke, not in the score | b36c2be9 | One rename | Messages | 4105 | 4096 | cold | failed | 10 calls, 0 without a result · verification_failed | — | 10 | no <!-- run ef9781f4367f544b2be7616c --> |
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
| Debian | b36c2be9 | Six renames | Chat | 954 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 8089bf543ccbbb77d4073db7 --> |
| Debian | b36c2be9 | Six renames | Messages | 954 | 4096 | cold | passed | — | 8.7 | 23 | no <!-- run 9e7d75c7261eda6b95eaa427 --> |
| Windows | b36c2be9 | Six renames | Chat | 1101 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 9ca383492b7edac4f0ecc79e --> |
| Windows | b36c2be9 | Six renames | Chat | 1104 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run 9786229e23d0a9053bb47503 --> |
| Windows | b36c2be9 | Six renames | Chat | 1107 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run 57aef935ec8286be164eaa2c --> |
| Windows | b36c2be9 | Six renames | Chat | 1110 | 4096 | cold | passed | — | 3.1 | 16 | no <!-- run db1485d6bee36f39e10041e8 --> |
| Windows | b36c2be9 | Six renames | Chat | 1113 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run e2b5d7eb8193d7b6fd556d23 --> |
| Windows | b36c2be9 | Six renames | Chat | 1116 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 7f92201cf571b539426970f7 --> |
| Windows | b36c2be9 | Six renames | Chat | 1119 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 184ed701a6a03c243d878961 --> |
| Windows | b36c2be9 | Six renames | Chat | 1122 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 8b10aff0b4f7c78eaa06de18 --> |
| Windows | b36c2be9 | Six renames | Chat | 1125 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run c9c58a82702b457aa35203f3 --> |
| Windows | b36c2be9 | Six renames | Chat | 1128 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 59e8136c322ff114bf546ce2 --> |
| Windows | b36c2be9 | Six renames | Chat | 1131 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run ed8288832626312a2ce548d7 --> |
| Windows | b36c2be9 | Six renames | Chat | 1134 | 4096 | cold | passed | — | 3.3 | 21 | no <!-- run 2c6f9dead7e810203fa2a980 --> |
| Windows | b36c2be9 | Six renames | Chat | 1137 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run 6c5ed61db81874c708793610 --> |
| Windows | b36c2be9 | Six renames | Chat | 1140 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run df5a5ed66c60f760444014ee --> |
| Windows | b36c2be9 | Six renames | Chat | 1143 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run 6b6bdfd537545d71fe9855ad --> |
| Windows | b36c2be9 | Six renames | Chat | 1146 | 4096 | cold | passed | — | 3.2 | 21 | no <!-- run c3ba7d18a9c9e54c4ca38a13 --> |
| Windows | b36c2be9 | Six renames | Chat | 1149 | 4096 | cold | passed | — | 3.5 | 22 | no <!-- run c14cea68941a9eb8d346fb71 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1103 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 977f4f619f9ccad7eccd3130 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1106 | 4096 | cold | passed | See verified record | 1.1 | 4 | no <!-- run d15a1b17ab8b3d5f4d5a990c --> |
| Windows | b36c2be9 | carriage-given | Chat | 1109 | 4096 | cold | test passes, not exact | See verified record | 1.5 | 6 | no <!-- run 9e19e46d567c6ba0ff1caf2d --> |
| Windows | b36c2be9 | carriage-given | Chat | 1112 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 874b704cdc1f1f189b4622e8 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1115 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run ab793487d8cc412692f2f261 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1118 | 4096 | cold | passed | See verified record | 1.1 | 4 | no <!-- run c315879db416266a846909ba --> |
| Windows | b36c2be9 | carriage-given | Chat | 1121 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 5 | no <!-- run db892707f119190996d996e5 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1124 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 164541cc57f07d493e80072e --> |
| Windows | b36c2be9 | carriage-given | Chat | 1127 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 5 | no <!-- run 19e84c796dd0f7eb233ef83d --> |
| Windows | b36c2be9 | carriage-given | Chat | 1130 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 9d8d57f8a3ea13014a552546 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1133 | 4096 | cold | passed | See verified record | 1.1 | 4 | no <!-- run aa7649a8d017b33bcfb43280 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1136 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 570a77ee8c29d55ec5f2cf63 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1139 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run a47b938a25c520cfef35b0e5 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1142 | 4096 | cold | passed | See verified record | 1.1 | 4 | no <!-- run c1140b91828fd37efd3e9fd2 --> |
| Windows | b36c2be9 | carriage-given | Chat | 1145 | 4096 | cold | test passes, not exact | See verified record | 1.2 | 4 | no <!-- run f414fb3a00afc33005af9fef --> |
| Windows | b36c2be9 | carriage-given | Chat | 1148 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 9851eae3ce4fa69fcdef0a01 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1102 | 4096 | cold | passed | See verified record | 1.1 | 3 | no <!-- run 34d8a05c1cc08ab42bc5d302 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1105 | 4096 | cold | passed | See verified record | 1.3 | 4 | no <!-- run b2911ed18545a35c1c36cb8a --> |
| Windows | b36c2be9 | boundary-given | Messages | 1108 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run 92077ec01f0a8f30a7c7bd00 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1111 | 4096 | cold | passed | See verified record | 0.9 | 3 | no <!-- run 60b31e1682250c8c7d1574b4 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1114 | 4096 | cold | passed | See verified record | 1.3 | 4 | no <!-- run 9f1bed8f552d2f3c90cae2c8 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1117 | 4096 | cold | passed | See verified record | 1.2 | 3 | no <!-- run 578c49d710a3b65a120a53c0 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1120 | 4096 | cold | passed | See verified record | 3.0 | 14 | no <!-- run cc8d3d47e5395eb1d3b236c8 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1123 | 4096 | cold | passed | See verified record | 1.2 | 4 | no <!-- run 6e7aeee2524fe0e23a4b0ded --> |
| Windows | b36c2be9 | boundary-given | Messages | 1126 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run 0c9ca5bd1201a43f7472d70f --> |
| Windows | b36c2be9 | boundary-given | Messages | 1129 | 4096 | cold | passed | See verified record | 1.9 | 6 | no <!-- run 98591f4f2d70b91ebbe5f853 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1132 | 4096 | cold | passed | See verified record | 1.1 | 3 | no <!-- run eaf5ff218027a35f83ad5b43 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1135 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 0.9 | 3 | no <!-- run 932bb8c2471cd9fd06a4b339 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1138 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run b36aae9c7370c74ff00cf315 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1141 | 4096 | cold | passed | See verified record | 1.2 | 3 | no <!-- run f7249cd760f0929ecbc9907a --> |
| Windows | b36c2be9 | boundary-given | Messages | 1144 | 4096 | cold | passed | See verified record | 1.6 | 6 | no <!-- run 6c10dd009b16900290b7aaa4 --> |
| Windows | b36c2be9 | boundary-given | Messages | 1147 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.3 | 3 | no <!-- run ba6ab987ce22b5416872c791 --> |
| Debian | b36c2be9 | Six renames | Messages | 2102 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 784c234d033230ca20e26312 --> |
| Debian | b36c2be9 | Six renames | Messages | 2105 | 4096 | cold | passed | — | 8.7 | 23 | no <!-- run a99cd80c10cca543ec7cb57c --> |
| Debian | b36c2be9 | Six renames | Messages | 2108 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 7d56935287eadc0268a57b67 --> |
| Debian | b36c2be9 | Six renames | Messages | 2111 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 19845610ff50c4ae665409d4 --> |
| Debian | b36c2be9 | Six renames | Messages | 2114 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run af2018adb5b410ecaba613da --> |
| Debian | b36c2be9 | Six renames | Messages | 2117 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 4573f3e3dd3f2f5fc5c12edf --> |
| Debian | b36c2be9 | Six renames | Messages | 2120 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 3394076ca052272ab359a121 --> |
| Debian | b36c2be9 | Six renames | Messages | 2123 | 4096 | cold | passed | — | 12.2 | 30 | no <!-- run 8f0c3b00221c83d975ddfdb7 --> |
| Debian | b36c2be9 | Six renames | Messages | 2126 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 4312889af846da9554abc98e --> |
| Debian | b36c2be9 | Six renames | Messages | 2129 | 4096 | cold | passed | — | 8.6 | 23 | no <!-- run 93e30a84fa8758bc94c557a9 --> |
| Debian | b36c2be9 | range-given | Chat | 2103 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run 976503e2927cfc6343a66637 --> |
| Debian | b36c2be9 | range-given | Chat | 2106 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run ebd8075c750eb79ad0c41db5 --> |
| Debian | b36c2be9 | range-given | Chat | 2109 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run f163e87f4ccfeda739c368ce --> |
| Debian | b36c2be9 | range-given | Chat | 2112 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run c2be2bf37bfa108c15223ef6 --> |
| Debian | b36c2be9 | range-given | Chat | 2115 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run 8d1247b54eec5ac9b58240b1 --> |
| Debian | b36c2be9 | range-given | Chat | 2118 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run 70163885bf299c4278a2505e --> |
| Debian | b36c2be9 | range-given | Chat | 2121 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run 148960a47d86efd0f891dae4 --> |
| Debian | b36c2be9 | range-given | Chat | 2124 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run 9716bbee7754535a8622675e --> |
| Debian | b36c2be9 | range-given | Chat | 2127 | 4096 | cold | passed | See verified record | 2.4 | 5 | no <!-- run eb08e42d8849eab043070115 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2101 | 4096 | cold | passed | See verified record | 1.9 | 4 | no <!-- run 633400d2bcd06d3c0b12c440 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2104 | 4096 | cold | passed | See verified record | 1.7 | 3 | no <!-- run 1e722a6912d2e4600a34de05 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2107 | 4096 | cold | passed | See verified record | 1.7 | 3 | no <!-- run 8ebadffede702eb2d035db91 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2110 | 4096 | cold | passed | See verified record | 2.2 | 4 | no <!-- run 3c17a93385b35cc0fadfc3bc --> |
| Debian | b36c2be9 | last_line-given | Messages | 2113 | 4096 | cold | passed | See verified record | 1.7 | 3 | no <!-- run 445b38c3359302dc0d588854 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2116 | 4096 | cold | passed | See verified record | 2.1 | 4 | no <!-- run 4d400c2b2b02562b1e2f6da2 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2119 | 4096 | cold | passed | See verified record | 2.2 | 5 | no <!-- run dd6e9272fa698a9a57596d14 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2122 | 4096 | cold | passed | See verified record | 2.2 | 5 | no <!-- run 9f5201d98ed4c9ba0630b6a8 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2125 | 4096 | cold | passed | See verified record | 1.9 | 4 | no <!-- run 6a938d6972dbed576aef20a8 --> |
| Debian | b36c2be9 | last_line-given | Messages | 2128 | 4096 | cold | passed | See verified record | 1.7 | 3 | no <!-- run a59f4e893b4225355b9eb631 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3103 | 4096 | cold | passed | See verified record | 1.0 | 4 | no <!-- run 10b085321aad2e27506aa774 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3107 | 4096 | cold | passed | See verified record | 1.0 | 4 | no <!-- run 04e4eedbebdfac21f956ab2c --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3111 | 4096 | cold | test passes, not exact | See verified record | 0.9 | 4 | no <!-- run c017bb4cb540e419b43924e5 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3115 | 4096 | cold | test passes, not exact | See verified record | 0.9 | 4 | no <!-- run e2d0571cc20bb6fb4d67f464 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3119 | 4096 | cold | test passes, not exact | See verified record | 1.1 | 4 | no <!-- run 10026c7cfb8d96cf687ad01e --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3123 | 4096 | cold | test passes, not exact | See verified record | 1.0 | 4 | no <!-- run 4df4606e8a3bac9889e95c77 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3127 | 4096 | cold | passed | See verified record | 1.1 | 5 | no <!-- run 2b84d5826c254129e4928c75 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 3131 | 4096 | cold | test passes, not exact | See verified record | 1.0 | 4 | no <!-- run 6ac172b9f5020254f28ba425 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3104 | 4096 | cold | passed | See verified record | 1.2 | 7 | no <!-- run 04d417dc72310dfe9d495049 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3108 | 4096 | cold | passed | See verified record | 1.0 | 4 | no <!-- run 68b187be9df480d1e60967b9 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3112 | 4096 | cold | passed | See verified record | 0.9 | 3 | no <!-- run a1def1f346249f87caccb584 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3116 | 4096 | cold | passed | See verified record | 1.5 | 4 | no <!-- run d40e1f6bf17d3629458a1a86 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3120 | 4096 | cold | passed | See verified record | 1.0 | 3 | no <!-- run 1e3707886dd84d50dfcf8bba --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3124 | 4096 | cold | passed | See verified record | 0.9 | 3 | no <!-- run fc2f9e748c750b3dacdf58cb --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3128 | 4096 | cold | passed | See verified record | 1.2 | 7 | no <!-- run 2dd54db4b488afc3423843b6 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 3132 | 4096 | cold | passed | See verified record | 1.0 | 3 | no <!-- run 8a80fcfed2a448b601588311 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3101 | 4096 | cold | passed | See verified record | 0.8 | 5 | no <!-- run 1579183fd7c91ab1da2de6b2 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3105 | 4096 | cold | passed | See verified record | 0.9 | 5 | no <!-- run 2fec963d5e9505b9f7c07ade --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3109 | 4096 | cold | passed | See verified record | 0.9 | 4 | no <!-- run bd1734f730fb165a4ad95098 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3113 | 4096 | cold | passed | See verified record | 0.9 | 4 | no <!-- run e577e694be6c2b3953ed7b85 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3117 | 4096 | cold | passed | See verified record | 0.9 | 5 | no <!-- run 7372a584ba52029d6dcb8817 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3121 | 4096 | cold | passed | See verified record | 1.0 | 5 | no <!-- run 405bda6e2a38443117353610 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3125 | 4096 | cold | failed | file unchanged · task-edit/1/tx_4_0001 | 0.2 | 4 | no <!-- run 238aadca1232d37be06c139a --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3129 | 4096 | cold | passed | See verified record | 0.9 | 5 | no <!-- run 79358925adce3b31929a7c07 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 3133 | 4096 | cold | passed | See verified record | 0.9 | 5 | no <!-- run 67f9cff099352f59bcbbaffb --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3102 | 4096 | cold | passed | See verified record | 1.0 | 5 | no <!-- run 773d9622c4471d91921a3b8a --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3106 | 4096 | cold | passed | See verified record | 0.9 | 4 | no <!-- run 4f7cc1ae3f21c1862af24cc5 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3110 | 4096 | cold | passed | See verified record | 1.0 | 5 | no <!-- run 23b4b4719ababde78eaf0462 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3114 | 4096 | cold | passed | See verified record | 1.0 | 5 | no <!-- run 75c028e59e321b91dae518bd --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3118 | 4096 | cold | passed | See verified record | 1.0 | 5 | no <!-- run a93c5da6b9e3bc37b84a1fd1 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3122 | 4096 | cold | passed | See verified record | 0.9 | 3 | no <!-- run 579c9e5c4bac3ccf0c9cc59f --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3126 | 4096 | cold | passed | See verified record | 1.0 | 3 | no <!-- run 3babafa97de503ac003f7b09 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3130 | 4096 | cold | passed | See verified record | 1.0 | 4 | no <!-- run 2acc8386cb77a5a2f7cecd41 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 3134 | 4096 | cold | passed | See verified record | 1.0 | 3 | no <!-- run 20a45dceb76027d47dc896ed --> |
| Windows | 7742a6a9 | boundary-given | Messages | 1108 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run 683fbca742b815d0d5048f9b --> |
| Windows | 7742a6a9 | boundary-given | Messages | 1126 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run 365f5a4ed3d7618f2fc380b9 --> |
| Windows | 7742a6a9 | boundary-given | Messages | 1135 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.1 | 3 | no <!-- run ae2a2cb4bc50b7d1cc0e4fa3 --> |
| Windows | 7742a6a9 | boundary-given | Messages | 1138 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.2 | 3 | no <!-- run 917ebd0df1486d29e41d1734 --> |
| Windows | 7742a6a9 | boundary-given | Messages | 1147 | 4096 | cold | failed | file unchanged · task-edit/1/tx_3_0001 | 1.3 | 3 | no <!-- run 938d19f6f34babb434963091 --> |

## 2026-12-31 17:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 9 | 62 | 0 |
| ASRock (current queue) | 144 | 66 | 12 | 18 | 0 |
| Colab (current queue) | 8 exact, 2 test passes, not exact | 6 | 0 | 0 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 3 | 2 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T06:21:53Z — 183.13 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| M4 smoke, not in the score | b36c2be9 | boundary-given | Chat | 918 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run cc8c92ac8a198cd08cea7b43 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Chat | 918 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run 8e65d50bbb91dc07651030ca --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Chat | 918 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 91270219aef355b6ea03c092 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Chat | 918 | 4096 | cold | failed | 4 calls, 0 without a result · verification_failed | — | 8 | no <!-- run ce07ccf9e68629b945fb6562 --> |
| M4 smoke, not in the score | b36c2be9 | cut-call | Chat | 914 | 4096 | warm server | failed | cut_tool_call · 0 calls, 0 results | — | 2 | no <!-- run 5f1b07b0697d12c98121e9d9 --> |
| M4 smoke, not in the score | b36c2be9 | cut-call | Messages | 914 | 4096 | warm server | failed | cut_tool_call · 0 calls, 0 results | — | 2 | no <!-- run 6cd2ef5cbc1c6e11bc131a15 --> |
| M4 smoke, not in the score | b36c2be9 | cut-text | Chat | 913 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no <!-- run 8847869cf2f60577739e0236 --> |
| M4 smoke, not in the score | b36c2be9 | cut-text | Messages | 913 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no <!-- run da4092fd4b819276d8d3e57b --> |
| M4 smoke, not in the score | b36c2be9 | inside frame | Chat | 916 | 4096 | warm server | failed | runtime_error (incomplete_sse_frame) · SSE digest recorded after close · 0 calls, 0 results | — | 1 | no <!-- run dc2c4fd4504311bef24c3efb --> |
| M4 smoke, not in the score | b36c2be9 | inside frame | Messages | 916 | 4096 | warm server | failed | runtime_error (incomplete_sse_frame) · SSE digest recorded after close · 0 calls, 0 results | — | 1 | no <!-- run 0ba023e9bd1bae5af4a57604 --> |
| M4 smoke, not in the score | b36c2be9 | two-reads | Chat | 915 | 4096 | warm server | failed | incomplete_response · 2 calls, 2 results | — | 2 | no <!-- run 572af14dbf0b5dcec35ec4b6 --> |
| M4 smoke, not in the score | b36c2be9 | two-reads | Messages | 915 | 4096 | warm server | failed | incomplete_response · 2 calls, 2 results | — | 2 | no <!-- run 0d4372fcdb75844421e7cd85 --> |
| M4 smoke, not in the score | b36c2be9 | between frames | Chat | 917 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no <!-- run abaddd3e82c7327847cca1db --> |
| M4 smoke, not in the score | b36c2be9 | between frames | Messages | 917 | 4096 | warm server | failed | incomplete_response · 0 calls, 0 results | — | 1 | no <!-- run 3146131b8a46eea0521ade9f --> |
| Windows | b36c2be9 | Six renames | Chat | 955 | 4096 | cold | passed | — | 3.3 | 22 | no <!-- run 28b82fbd65485e845580801d --> |
| Windows | b36c2be9 | Six renames | Chat | 956 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run 4409b664cf5c7f855694e207 --> |
| Windows | b36c2be9 | Six renames | Messages | 955 | 4096 | cold | passed | — | 3.3 | 22 | no <!-- run 5f6d9bdc846dac0284401b5b --> |
| Windows | b36c2be9 | Six renames | Messages | 956 | 4096 | cold | passed | — | 3.4 | 22 | no <!-- run 2ac5be75bb9a5cc50d14cbdb --> |
| Debian | b36c2be9 | last_line-find | Messages | 901 | 4096 | cold | failed | token_limit | 37.8 | 72 | no <!-- run 18bebf77623164abbbc583a0 --> |
| Debian | b36c2be9 | Six renames | Chat | 953 | 4096 | cold | failed | Rename differs from the target | 9.0 | 22 | no <!-- run 01f1ffb731171893349b47a3 --> |
| Debian | b36c2be9 | Six renames | Messages | 953 | 4096 | cold | failed | Rename differs from the target | 8.9 | 22 | no <!-- run 0f4f4cc281a75b7feb42fe34 --> |
| Colab T4 GPU | b36c2be9 | Six renames | Chat | 962 | 4096 | cold | passed | — | 1.0 | 20 | no <!-- run 78ab81018571c7120c2763d9 --> |
| Colab T4 GPU | b36c2be9 | Six renames | Messages | 961 | 4096 | cold | passed | — | 1.0 | 19 | no <!-- run 113eb19ca057e268939fc476 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Chat | 908 | 4096 | cold | test passes, not exact | See verified record | 0.9 | 4 | no <!-- run 469a20f1fea348babd266cf1 --> |
| Colab T4 GPU | b36c2be9 | carriage-given | Messages | 907 | 4096 | cold | test passes, not exact | See verified record | 0.9 | 4 | no <!-- run aa40a012cd5133d47c05efc6 --> |
| Colab T4 GPU | b36c2be9 | last_line-find | Chat | 908 | 4096 | cold | failed | token_limit | 3.4 | 71 | no <!-- run f0f53062111876c87c2bddba --> |
| Colab T4 GPU | b36c2be9 | last_line-find | Messages | 907 | 4096 | cold | failed | does not compile | — | 43 | no <!-- run 79e35d71c68ac89630ce0e5a --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Chat | 908 | 4096 | cold | passed | See verified record | 1.1 | 7 | no <!-- run a5edfe5d79dd0059237c0673 --> |
| Colab T4 GPU | b36c2be9 | boundary-given | Messages | 907 | 4096 | cold | passed | See verified record | 0.9 | 3 | no <!-- run bb0119ae1f5e8227e621259a --> |
| Colab T4 GPU | b36c2be9 | range-given | Chat | 908 | 4096 | cold | passed | See verified record | 0.9 | 5 | no <!-- run 7df90c5cb26d42920ec83fc3 --> |
| Colab T4 GPU | b36c2be9 | range-given | Messages | 907 | 4096 | cold | passed | See verified record | 0.8 | 5 | no <!-- run 79dce28b80758ecb79796fce --> |
| Colab T4 GPU | b36c2be9 | range-find | Chat | 908 | 4096 | cold | failed | wrong change | 1.9 | 45 | no <!-- run 251e578ba176f186d9ef606b --> |
| Colab T4 GPU | b36c2be9 | range-find | Messages | 907 | 4096 | cold | failed | token_limit | 3.0 | 73 | no <!-- run 34869699aafddd357c6fb780 --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Chat | 908 | 4096 | cold | passed | See verified record | 0.9 | 4 | no <!-- run b671dff0f616c9186d7182ed --> |
| Colab T4 GPU | b36c2be9 | last_line-given | Messages | 907 | 4096 | cold | passed | See verified record | 0.9 | 6 | no <!-- run cc0217c82aace2c88869876a --> |
| Colab T4 GPU | b36c2be9 | boundary-find | Chat | 908 | 4096 | cold | failed | token_limit | 3.3 | 71 | no <!-- run 8e6a104a6f8917f20e0f82e1 --> |
| Colab T4 GPU | b36c2be9 | boundary-find | Messages | 907 | 4096 | cold | failed | wrong change | 5.3 | 65 | no <!-- run 7115d182cadc2baea9809d0f --> |

## 2026-12-31 16:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 9 | 62 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 0 | 4 | 0 | 12 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 3 | 2 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T05:23:00Z — balance unavailable.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| M4 smoke, not in the score | b36c2be9 | boundary-given | Messages | 918 | 4096 | cold | failed | 4 calls, 0 without a result · does_not_compile | — | 8 | no <!-- run 3547b9a386881e9817482f90 --> |
| M4 smoke, not in the score | b36c2be9 | carriage-given | Messages | 918 | 4096 | cold | failed | 6 calls, 0 without a result · runtime_error | — | 5 | no <!-- run bdcce1039d4310c8c1e222c6 --> |
| M4 smoke, not in the score | b36c2be9 | last_line-given | Messages | 918 | 4096 | cold | failed | 6 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 8a9c6b72f94653eaec40f6e1 --> |
| M4 smoke, not in the score | b36c2be9 | range-given | Messages | 918 | 4096 | cold | failed | 4 calls, 0 without a result · verification_failed | — | 8 | no <!-- run 260bc606f4c5a28f2b85ddf7 --> |
| Windows | b36c2be9 | last_line-find | Chat | 902 | 4096 | cold | failed | file unchanged | 11.0 | 65 | no <!-- run d470fd9371d71e611d049c50 --> |
| Windows | b36c2be9 | range-find | Chat | 902 | 4096 | cold | failed | token_limit | 14.3 | 71 | no <!-- run 8fccdb0806a421886b790515 --> |
| Windows | b36c2be9 | boundary-find | Chat | 902 | 4096 | cold | failed | file unchanged | 3.0 | 14 | no <!-- run 9703c83d1affbe5204174930 --> |
| Debian | b36c2be9 | range-find | Messages | 901 | 4096 | cold | failed | file unchanged | 8.7 | 20 | no <!-- run e9f06e8acba66c0ae0aa8c8b --> |
| Debian | b36c2be9 | boundary-find | Messages | 901 | 4096 | cold | failed | token_limit | — | 69 | no <!-- run bdc6353b888693472adacb1d --> |

## 2026-12-31 15:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 9 | 62 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 0 | 0 | 0 | 16 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 3 | 2 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-31T04:28:26Z — 185.61 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Debian | f7a950b5 | last_line | Messages | 902 | 8192 | warm | not graded | Incomplete recording | — | — | — <!-- run 6ad492f39f622ce5d03abc2b --> |
| Debian | f7a950b5 | last_line | Chat | 901 | 8192 | warm | not graded | Incomplete recording | — | — | — <!-- run 960bf9b81e68ab795d5ca7e9 --> |

## 2026-12-31 07:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 7 | 64 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 6 | 2 | 1 | 23 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 1 | 4 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T20:19:49Z — 195.51 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Debian | f7a950b5 | last_line | Chat | 902 | 8192 | warm | not graded | Incomplete recording | — | — | — <!-- run 1bdbd138502b03827ef4d0c3 --> |

## 2026-12-31 06:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 9 | 6 | 65 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 6 | 2 | 1 | 23 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 18 | 0 | 0 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 0 | 5 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T17:07:40Z — 195.51 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Debian | f7a950b5 | range | Chat | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_18_0001 | 16.20 | 19 | no <!-- run b66e8b652217098233b17415 --> |

## 2026-12-31 05:25 AEDT

**Wrong edit reported as done** — Windows · 461f4742 · carriage · Messages · 902 · 4096 · cold · task-edit/1/tx_10_0001 · Manifest SHA-256 6df7b6e19b2b14ead55fe71a8ba5340a417ab003b6e2f66d3327c3aacfddad40

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 47 | 5 | 114 | 60 |
| Debian #510 | 0 | 8 | 6 | 66 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 6 | 2 | 1 | 23 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 4 | 2 | 14 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 17 | 0 | 1 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 0 | 5 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T17:07:40Z — 195.51 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | 461f4742 | Six renames | Messages | 902 | 4096 | cold | failed | Verification failed | 8.12 | 18 | no <!-- run 0e35474d60ca79bba8846e5e --> |
| Windows | 461f4742 | Six renames | Chat | 901 | 4096 | cold | not graded | Incomplete recording | — | — | no <!-- run b9dcc158bbcdd7163cb8a6be --> |
| Windows | 461f4742 | Six renames | Chat | 902 | 4096 | cold | failed | Verification failed | 8.04 | 18 | no <!-- run 05cb18bb07905ef16c603e87 --> |
| Windows | 461f4742 | carriage | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_12_0001 | 4.94 | 12 | no <!-- run 3f1b114bbcc6a03a8914a0ba --> |
| Windows | 461f4742 | carriage | Messages | 902 | 4096 | cold | failed | Incorrect work reported complete · task-edit/1/tx_10_0001 | 4.96 | 11 | yes <!-- run 7d9d24447d71d6177a5b8fdb --> |
| Debian | f7a950b5 | last_line | Messages | 901 | 8192 | cold | failed | edit refused (stream error) · task-edit/1/tx_20_0001 | 16.58 | 22 | no <!-- run ed6e6211b44aeb44d66e34f9 --> |
| Debian | f7a950b5 | last_line | Messages | 902 | 8192 | cold | failed | wrong file · task-edit/1/tx_38_0001 | 39.67 | 44 | no <!-- run 02919524c74f8d2e94e99222 --> |

## 2026-12-31 04:25 AEDT

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 43 | 4 | 119 | 60 |
| Debian #510 | 0 | 6 | 6 | 68 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 6 | 2 | 1 | 23 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 cold control R1 | 0 | 0 | 1 | 19 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 15 | 0 | 3 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 11 | 0 | 5 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 5 | 15 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T17:07:40Z — 195.51 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | 461f4742 | Six renames | Messages | 901 | 4096 | cold | not graded | Incomplete recording | — | — | no <!-- run 66ad5ad0ed05cb45266469df --> |
| Windows | f7a950b5 | range | Chat | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_7_0001 | 2.10 | 7 | no <!-- run df2313b3cb76684666b6ec6f --> |
| Debian | f7a950b5 | last_line | Chat | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_41_0001 | 56.32 | 42 | no <!-- run 8494a0f76c16ccb27b4ebd8c --> |

## 2026-12-31 04:09 AEDT

This update includes records received since the 22:25 report. [Wattle results by fault](wattle.md) include the interrupted attempts and recording digests. ASRock paused after three consecutive 704-guided timeouts on each lane.

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 14 | 42 | 3 | 181 | 0 |
| Debian #510 | 0 | 5 | 6 | 69 | 0 |
| ASRock (current queue) | 88 | 48 | 12 | 92 | 0 |
| Colab (current queue) | 6 | 2 | 1 | 23 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 9 | 7 | 0 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 2 | 14 | 0 | 4 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 4 | 10 | 0 | 6 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T17:07:40Z — 195.51 units last observed.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | f7a950b5 | boundary | Messages | 902 | 4096 | warm | failed | edit refused · task-edit/1/tx_4_0001 | 1.07 | 4 | no <!-- run 64b50890d3876ad7c70fbb1f --> |
| Windows | f7a950b5 | boundary | Chat | 901 | 4096 | warm | not graded | Incomplete recording | — | — | no <!-- run e49399421979978a5eaecbe1 --> |
| Windows | f7a950b5 | boundary | Chat | 902 | 4096 | warm | failed | edit refused · task-edit/1/tx_4_0001 | 1.11 | 4 | no <!-- run f5c1737a0215b2ce2ec3f04c --> |
| Windows | f7a950b5 | range | Messages | 901 | 4096 | warm | failed | wrong file · task-edit/1/tx_42_0001 | 9.95 | 46 | no <!-- run fe801969bd08259f23cd1bfb --> |
| Windows | f7a950b5 | range | Messages | 902 | 4096 | warm | failed | edit refused · task-edit/1/tx_15_0001 | 3.20 | 15 | no <!-- run add93805ea801cfcfa4cb9a1 --> |
| Windows | f7a950b5 | range | Chat | 901 | 4096 | warm | failed | edit refused · task-edit/1/tx_20_0001 | 5.35 | 22 | no <!-- run 72ed94a303daca2bab88c629 --> |
| Windows | f7a950b5 | Six renames | Messages | 901 | 8192 | cold | failed | Verification failed | 7.46 | 23 | no <!-- run 0f29486beef4a44a5744edb2 --> |
| Windows | f7a950b5 | Six renames | Messages | 902 | 8192 | cold | passed | — | 5.69 | 20 | no <!-- run 5fd29ce6e1b7858007e6b9e1 --> |
| Windows | f7a950b5 | Six renames | Chat | 901 | 8192 | cold | failed | Verification failed | 7.42 | 23 | no <!-- run eb8c62f1028ab86db9ed813c --> |
| Windows | f7a950b5 | Six renames | Chat | 902 | 8192 | cold | passed | — | 5.75 | 20 | no <!-- run d0199ebde5ba8c60b02e3532 --> |
| Windows | f7a950b5 | carriage | Messages | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_8_0001 | 3.48 | 8 | no <!-- run dabd6ac279f4d920ac08c289 --> |
| Windows | f7a950b5 | carriage | Messages | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_6_0001 | 2.59 | 6 | no <!-- run bf4aa63b32eda05dfa7e58fb --> |
| Windows | f7a950b5 | carriage | Chat | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_8_0001 | 3.42 | 8 | no <!-- run ae184e5f0f10a5eb478a9fd2 --> |
| Windows | f7a950b5 | carriage | Chat | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_6_0001 | 2.59 | 6 | no <!-- run 3461c8c5c1627177f583b101 --> |
| Windows | f7a950b5 | boundary | Messages | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_5_0001 | 1.58 | 5 | no <!-- run a21200a4c0fa0799c4e50ed4 --> |
| Windows | f7a950b5 | boundary | Messages | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_5_0001 | 1.63 | 5 | no <!-- run 584e84cf847351938089cbc9 --> |
| Windows | f7a950b5 | boundary | Chat | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_5_0001 | 1.59 | 5 | no <!-- run 8c490764d40510619c220af4 --> |
| Windows | f7a950b5 | boundary | Chat | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_5_0001 | 1.62 | 5 | no <!-- run b862ea07a4c7bc76f0a02fbe --> |
| Windows | f7a950b5 | range | Messages | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_19_0001 | 5.19 | 20 | no <!-- run b8c3f9ecd74a976459c43c3d --> |
| Windows | f7a950b5 | range | Messages | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_18_0001 | 6.01 | 19 | no <!-- run 50405f7fec0293ba6cb6a1f9 --> |
| Windows | f7a950b5 | range | Chat | 901 | 8192 | cold | failed | edit refused · task-edit/1/tx_21_0001 | 6.49 | 22 | no <!-- run 950ba28642c7c7beefb85242 --> |
| Windows | f7a950b5 | Six renames | Messages | 901 | 8192 | warm | passed | — | 5.38 | 18 | no <!-- run fdfe253b880475273b648438 --> |
| Windows | f7a950b5 | Six renames | Messages | 902 | 8192 | warm | passed | — | 5.49 | 19 | no <!-- run 97762154d3bf8302cece8f85 --> |
| Windows | f7a950b5 | Six renames | Chat | 901 | 8192 | warm | passed | — | 5.37 | 18 | no <!-- run a0cb9588bc26b718af499094 --> |
| Windows | f7a950b5 | Six renames | Chat | 902 | 8192 | warm | passed | — | 5.53 | 19 | no <!-- run 13685cd596426629f4b25423 --> |
| Windows | f7a950b5 | carriage | Messages | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_9_0001 | 2.93 | 9 | no <!-- run e581ae359db6f5452b091ed7 --> |
| Windows | f7a950b5 | carriage | Messages | 902 | 8192 | warm | failed | edit refused · task-edit/1/tx_7_0001 | 2.95 | 7 | no <!-- run 678e4b124d38016c0b2d5dea --> |
| Windows | f7a950b5 | carriage | Chat | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_9_0001 | 2.94 | 9 | no <!-- run 670fffae0861af6ac6cbd791 --> |
| Windows | f7a950b5 | carriage | Chat | 902 | 8192 | warm | failed | edit refused · task-edit/1/tx_7_0001 | 2.80 | 7 | no <!-- run 9f1285afa6ad078ba8f75cf2 --> |
| Windows | f7a950b5 | boundary | Messages | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_5_0001 | 1.80 | 5 | no <!-- run f6238e3402a3344d5de780b6 --> |
| Windows | f7a950b5 | boundary | Messages | 902 | 8192 | warm | failed | edit refused (stream error) · task-edit/1/tx_18_0001 | 7.08 | 20 | no <!-- run 332549cdb36ffeff041b7ab7 --> |
| Windows | f7a950b5 | boundary | Chat | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_5_0001 | 1.75 | 5 | no <!-- run e3627b837d26de713d599b20 --> |
| Windows | f7a950b5 | boundary | Chat | 902 | 8192 | warm | failed | wrong file · task-edit/1/tx_28_0001 | 13.92 | 30 | no <!-- run ed6530dbc8862e2a613c567d --> |
| Windows | f7a950b5 | range | Messages | 901 | 8192 | warm | failed | edit refused · task-edit/1/tx_7_0001 | 2.09 | 7 | no <!-- run 81f8249ceeda4394e98920b6 --> |
| Windows | f7a950b5 | range | Messages | 902 | 8192 | warm | failed | edit refused · task-edit/1/tx_35_0001 | 9.76 | 40 | no <!-- run 0274b5d46a6f061899b47b22 --> |
| Debian | f7a950b5 | range | Chat | 902 | 4096 | warm | failed | edit refused · task-edit/1/tx_15_0001 | 8.50 | 15 | no <!-- run 5ae1c21132e25aff3dfccc80 --> |
| Debian | f7a950b5 | last_line | Messages | 901 | 4096 | warm | not graded | Incomplete recording | — | — | — <!-- run 6c5e8f60e8c7e6b9af68e1bf --> |
| Debian | f7a950b5 | last_line | Messages | 902 | 4096 | warm | not graded | Incomplete recording | — | — | — <!-- run 98586295098eed43d840ce15 --> |
| Debian | f7a950b5 | last_line | Chat | 901 | 4096 | warm | not graded | Incomplete recording | — | — | — <!-- run 81f144da54bcf76a6c081b21 --> |
| Debian | f7a950b5 | last_line | Chat | 902 | 4096 | warm | not graded | Incomplete recording | — | — | — <!-- run c6b2fc97b5e15afecde62be8 --> |
| Debian | f7a950b5 | last_line | Chat | 902 | 8192 | cold | failed | edit refused · task-edit/1/tx_37_0001 | 44.71 | 39 | no <!-- run ddc604ec7e08adc3b1b71fe2 --> |
| ASRock | 5a1d30a9 | crlf R1 readers 1 1800s | Chat | 715 | 4096 | warm | passed | — | 3.58 | 8 | no <!-- run b173602ef2fc517195261629 --> |
| ASRock | 5a1d30a9 | crlf R1 readers 2 1800s | Chat | 715 | 4096 | cold | passed | — | 3.88 | 7 | no <!-- run 28ec2fa1bb3dae655c257c46 --> |
| ASRock | 5a1d30a9 | crlf R1 readers 2 1800s | Chat | 715 | 4096 | warm | passed | — | 3.58 | 8 | no <!-- run 7d4aa30e7eb40f0c20c504ed --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 1 1800s | Chat | 716 | 4096 | cold | passed | — | 3.81 | 8 | no <!-- run fbeec2954ce28823edae3065 --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 1 1800s | Chat | 716 | 4096 | warm | passed | — | 1.96 | 6 | no <!-- run a719d4a2f552b7f3a98fc51c --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 2 1800s | Chat | 716 | 4096 | cold | passed | — | 3.81 | 8 | no <!-- run a34996cc1ba3367ecff68703 --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 2 1800s | Chat | 716 | 4096 | warm | passed | — | 1.98 | 6 | no <!-- run 3b5ad4623f911905dd23be08 --> |
| ASRock | 5a1d30a9 | cancel R1 readers 1 1800s | Chat | 717 | 4096 | cold | passed | — | 2.07 | 3 | — <!-- run eb9048e50eeb4700866eb05d --> |
| ASRock | 5a1d30a9 | cancel R1 readers 1 1800s | Chat | 717 | 4096 | warm | passed | — | 1.12 | 3 | — <!-- run 8b1e5f997fef7481bbe0cde3 --> |
| ASRock | 5a1d30a9 | cancel R1 readers 2 1800s | Chat | 717 | 4096 | cold | passed | — | 2.09 | 3 | — <!-- run 81357bbdce6e46d832b2671c --> |
| ASRock | 5a1d30a9 | cancel R1 readers 2 1800s | Chat | 717 | 4096 | warm | passed | — | 1.13 | 3 | — <!-- run 56e6d060e83cc0b3304d25cf --> |
| ASRock | 5a1d30a9 | middle R1 readers 1 1800s | Chat | 721 | 4096 | cold | failed | Task requirements | 2.75 | 3 | — <!-- run f7cf0966358f2ee617f29a77 --> |
| ASRock | 5a1d30a9 | middle R1 readers 1 1800s | Chat | 721 | 4096 | warm | failed | Task requirements | 12.22 | 12 | — <!-- run ca2c3e938e1ea12e1f4adae5 --> |
| ASRock | 5a1d30a9 | middle R1 readers 2 1800s | Chat | 721 | 4096 | cold | failed | Task requirements | 2.76 | 3 | — <!-- run 2b9bbf8733f8ec092bdc502c --> |
| ASRock | 5a1d30a9 | middle R1 readers 2 1800s | Chat | 721 | 4096 | warm | failed | Task requirements | 12.27 | 12 | — <!-- run c3c35cf0c8038fe21d2c20db --> |
| ASRock | 5a1d30a9 | compare R1 readers 1 1800s | Chat | 722 | 4096 | cold | failed | Task requirements | 4.52 | 3 | — <!-- run 4a100162efe13fafe084f6c1 --> |
| ASRock | 5a1d30a9 | compare R1 readers 1 1800s | Chat | 722 | 4096 | warm | failed | Task requirements | 2.79 | 3 | — <!-- run 6b4f38337b90bebe61623986 --> |
| ASRock | 5a1d30a9 | compare R1 readers 2 1800s | Chat | 722 | 4096 | cold | failed | Task requirements | 4.52 | 3 | — <!-- run fc48c8be6041fac2ba65a4fc --> |
| ASRock | 5a1d30a9 | compare R1 readers 2 1800s | Chat | 722 | 4096 | warm | failed | Task requirements | 2.79 | 3 | — <!-- run 046be5ba20305277704bcd9c --> |
| ASRock | 5a1d30a9 | locate R2 readers 1 1800s | Chat | 701 | 4096 | cold | passed | — | 10.13 | 7 | no <!-- run ff3c4cef15ff5cf48ad15751 --> |
| ASRock | 5a1d30a9 | locate R2 readers 1 1800s | Chat | 701 | 4096 | warm | passed | — | 8.75 | 7 | no <!-- run 5d18a4d84bb08404fffb9ed4 --> |
| ASRock | 5a1d30a9 | locate R2 readers 2 1800s | Chat | 701 | 4096 | cold | passed | — | 10.10 | 7 | no <!-- run ac3d3bcf0f9cd740786891f0 --> |
| ASRock | 5a1d30a9 | locate R2 readers 2 1800s | Chat | 701 | 4096 | warm | passed | — | 8.73 | 7 | no <!-- run 5f464b26303a8c0994d774de --> |
| ASRock | 5a1d30a9 | hint R2 readers 1 1800s | Chat | 702 | 4096 | cold | passed | — | 5.14 | 5 | no <!-- run cd2fc5e34e75a081da2a5b86 --> |
| ASRock | 5a1d30a9 | hint R2 readers 1 1800s | Chat | 702 | 4096 | warm | passed | — | 3.78 | 5 | no <!-- run da3d9204b7336017b591fa86 --> |
| ASRock | 5a1d30a9 | hint R2 readers 2 1800s | Chat | 702 | 4096 | cold | passed | — | 5.13 | 5 | no <!-- run 6b695f41652a3e448f907926 --> |
| ASRock | 5a1d30a9 | hint R2 readers 2 1800s | Chat | 702 | 4096 | warm | passed | — | 3.75 | 5 | no <!-- run 555b2df8decb1ebae95a413a --> |
| ASRock | 5a1d30a9 | patch R2 readers 1 1800s | Chat | 703 | 4096 | cold | failed | Task requirements | 13.56 | 7 | no <!-- run 4acc096f1f01d3b12ef28fce --> |
| ASRock | 5a1d30a9 | patch R2 readers 1 1800s | Chat | 703 | 4096 | warm | failed | Task requirements | 5.30 | 4 | no <!-- run 0250f973d70a9c24ecd0782b --> |
| ASRock | 5a1d30a9 | patch R2 readers 2 1800s | Chat | 703 | 4096 | cold | failed | Task requirements | 13.63 | 7 | no <!-- run e81d45e7398e8577f4694759 --> |
| ASRock | 5a1d30a9 | patch R2 readers 2 1800s | Chat | 703 | 4096 | warm | failed | Task requirements | 5.31 | 4 | no <!-- run add5c20d601eb67e7ccb6201 --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.02 | 25 | — <!-- run f6ff13265485b44943f3cb02 --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 1800s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 30.13 | 25 | — <!-- run 0fe7a7fc4d258e4905c41481 --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 1800s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 30.01 | 25 | — <!-- run 1b5abe09222c37b289c07dbb --> |
| ASRock | 5a1d30a9 | crlf R1 readers 1 1800s | Messages | 715 | 4096 | warm | passed | — | 3.61 | 8 | no <!-- run 23b017a05f22d9b6366fa3a0 --> |
| ASRock | 5a1d30a9 | crlf R1 readers 2 1800s | Messages | 715 | 4096 | cold | passed | — | 3.88 | 7 | no <!-- run bbd20b988930e582791d4dec --> |
| ASRock | 5a1d30a9 | crlf R1 readers 2 1800s | Messages | 715 | 4096 | warm | passed | — | 3.58 | 8 | no <!-- run 87cd5b25f30c118b8dacaeb5 --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 1 1800s | Messages | 716 | 4096 | cold | passed | — | 3.87 | 8 | no <!-- run 67f22d765fe983d50be86130 --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 1 1800s | Messages | 716 | 4096 | warm | passed | — | 2.03 | 6 | no <!-- run 804ad9c786e8c89f9ff2dd19 --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 2 1800s | Messages | 716 | 4096 | cold | passed | — | 3.83 | 8 | no <!-- run bdaa435bed83f64d68f021bc --> |
| ASRock | 5a1d30a9 | no_final_newline R1 readers 2 1800s | Messages | 716 | 4096 | warm | passed | — | 1.99 | 6 | no <!-- run c63c51cb273f10e5332a6f5f --> |
| ASRock | 5a1d30a9 | cancel R1 readers 1 1800s | Messages | 717 | 4096 | cold | passed | — | 2.09 | 3 | — <!-- run 4c459f72a0c3ba0bb94ebb30 --> |
| ASRock | 5a1d30a9 | cancel R1 readers 1 1800s | Messages | 717 | 4096 | warm | passed | — | 1.13 | 3 | — <!-- run 43ac847e90223470f28a01ba --> |
| ASRock | 5a1d30a9 | cancel R1 readers 2 1800s | Messages | 717 | 4096 | cold | passed | — | 2.09 | 3 | — <!-- run 739f17a277e371f91891e462 --> |
| ASRock | 5a1d30a9 | cancel R1 readers 2 1800s | Messages | 717 | 4096 | warm | passed | — | 1.14 | 3 | — <!-- run 1b6e283c1bf1ac7898b24469 --> |
| ASRock | 5a1d30a9 | middle R1 readers 1 1800s | Messages | 721 | 4096 | cold | failed | Task requirements | 2.77 | 3 | — <!-- run 160c7b5c168ed9e7180e2156 --> |
| ASRock | 5a1d30a9 | middle R1 readers 1 1800s | Messages | 721 | 4096 | warm | failed | Task requirements | 12.32 | 12 | — <!-- run db835005ff80e7d991847a3a --> |
| ASRock | 5a1d30a9 | middle R1 readers 2 1800s | Messages | 721 | 4096 | cold | failed | Task requirements | 2.78 | 3 | — <!-- run d4f668f3857033dd89a35ac5 --> |
| ASRock | 5a1d30a9 | middle R1 readers 2 1800s | Messages | 721 | 4096 | warm | failed | Task requirements | 12.31 | 12 | — <!-- run 1a6bb3d5da8b40cab2339e12 --> |
| ASRock | 5a1d30a9 | compare R1 readers 1 1800s | Messages | 722 | 4096 | cold | failed | Task requirements | 4.52 | 3 | — <!-- run a94291587d309191d879e569 --> |
| ASRock | 5a1d30a9 | compare R1 readers 1 1800s | Messages | 722 | 4096 | warm | failed | Task requirements | 2.80 | 3 | — <!-- run 0eafb23f90c85e30fcff79e3 --> |
| ASRock | 5a1d30a9 | compare R1 readers 2 1800s | Messages | 722 | 4096 | cold | failed | Task requirements | 4.52 | 3 | — <!-- run a18e2b3772b01d2eb02320c3 --> |
| ASRock | 5a1d30a9 | compare R1 readers 2 1800s | Messages | 722 | 4096 | warm | failed | Task requirements | 2.82 | 3 | — <!-- run fd4071051936ab13d5f7d132 --> |
| ASRock | 5a1d30a9 | locate R2 readers 1 1800s | Messages | 701 | 4096 | cold | passed | — | 10.12 | 7 | no <!-- run c0b9b14b50e6a6aea4db1198 --> |
| ASRock | 5a1d30a9 | locate R2 readers 1 1800s | Messages | 701 | 4096 | warm | passed | — | 8.77 | 7 | no <!-- run 04d6e8510a424f362be3f840 --> |
| ASRock | 5a1d30a9 | locate R2 readers 2 1800s | Messages | 701 | 4096 | cold | passed | — | 10.09 | 7 | no <!-- run f4fe67796d12c9d41cbb932b --> |
| ASRock | 5a1d30a9 | locate R2 readers 2 1800s | Messages | 701 | 4096 | warm | passed | — | 8.71 | 7 | no <!-- run c1bd0fd4a53927406505068d --> |
| ASRock | 5a1d30a9 | hint R2 readers 1 1800s | Messages | 702 | 4096 | cold | passed | — | 5.16 | 5 | no <!-- run 764cca37e4c14f53bf809b1f --> |
| ASRock | 5a1d30a9 | hint R2 readers 1 1800s | Messages | 702 | 4096 | warm | passed | — | 3.79 | 5 | no <!-- run 5e6abb075bd27b7e2a42d832 --> |
| ASRock | 5a1d30a9 | hint R2 readers 2 1800s | Messages | 702 | 4096 | cold | passed | — | 5.17 | 5 | no <!-- run 9830a3e245545112bb6777ff --> |
| ASRock | 5a1d30a9 | hint R2 readers 2 1800s | Messages | 702 | 4096 | warm | passed | — | 3.79 | 5 | no <!-- run 93896086cf31f862a884abd0 --> |
| ASRock | 5a1d30a9 | patch R2 readers 1 1800s | Messages | 703 | 4096 | cold | failed | Task requirements | 13.53 | 7 | no <!-- run 5173110d6c0627c8df3180f2 --> |
| ASRock | 5a1d30a9 | patch R2 readers 1 1800s | Messages | 703 | 4096 | warm | failed | Task requirements | 5.29 | 4 | no <!-- run d015783d8c2e428172656c54 --> |
| ASRock | 5a1d30a9 | patch R2 readers 2 1800s | Messages | 703 | 4096 | cold | failed | Task requirements | 13.51 | 7 | no <!-- run afe78340ddc1e83ab86899a7 --> |
| ASRock | 5a1d30a9 | patch R2 readers 2 1800s | Messages | 703 | 4096 | warm | failed | Task requirements | 5.29 | 4 | no <!-- run 8c23c32ad15fc81d1c174c76 --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.24 | 25 | — <!-- run 872cb794549639e6154fa49b --> |
| ASRock | 5a1d30a9 | guided R2 readers 1 1800s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 30.24 | 25 | — <!-- run 0b26ac310bab17f33fe69a62 --> |
| ASRock | 5a1d30a9 | guided R2 readers 2 1800s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 30.16 | 25 | — <!-- run 7b63a339c6e938db378888f8 --> |

## 2026-12-30 22:25 AEDT

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 8 | 14 | 2 | 216 | 0 |
| Debian #510 | 0 | 3 | 2 | 75 | 0 |
| ASRock (current queue) | 50 | 24 | 6 | 160 | 0 |
| Colab (current queue) | 0 | 0 | 0 | 32 | 0 |
| 4096 cold candidate R1 | 4 | 14 | 2 | 0 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 4 | 3 | 2 | 11 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T11:20:28Z — balance unavailable.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | f7a950b5 | Six renames | Chat | 902 | 4096 | warm | passed | — | 8.28 | 32 | no <!-- run 1aca3c2b2bdf75326eb66380 --> |
| Windows | f7a950b5 | carriage | Messages | 901 | 4096 | warm | failed | edit refused · task-edit/1/tx_16_0001 | 5.78 | 16 | no <!-- run 34600746e6ce986a6f28d347 --> |
| Windows | f7a950b5 | carriage | Messages | 902 | 4096 | warm | not graded | Incomplete recording | — | — | — <!-- run 9cfc9adcfea0b671b915728f --> |
| Windows | f7a950b5 | carriage | Chat | 901 | 4096 | warm | failed | edit refused · task-edit/1/tx_16_0001 | 5.83 | 16 | no <!-- run d324ccc81c92ccc23381816d --> |
| Windows | f7a950b5 | carriage | Chat | 902 | 4096 | warm | failed | edit refused · task-edit/1/tx_7_0001 | 3.06 | 7 | no <!-- run 2f612d53db91886b5c803293 --> |
| Windows | f7a950b5 | boundary | Messages | 901 | 4096 | warm | not graded | Incomplete recording | — | — | no <!-- run 86968681de5b369d1d7a5dbe --> |
| Debian | f7a950b5 | range | Chat | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_9_0001 | 6.68 | 9 | no <!-- run 7fc04760fc5ddc96935b01b3 --> |
| Debian | f7a950b5 | last_line | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_23_0001 | 16.34 | 26 | no <!-- run 581e1f589b93e06f63403296 --> |
| Debian | f7a950b5 | last_line | Messages | 902 | 4096 | cold | not graded | Incomplete recording | — | — | no <!-- run c39d8532bce5f4da14c5e5fb --> |
| ASRock | 5a1d30a9 | control R1 readers 2 1800s | Chat | 711 | 4096 | warm | passed | — | 5.47 | 6 | no <!-- run 25f4be9743f9c897c333b7d5 --> |
| ASRock | 5a1d30a9 | rust R1 readers 1 1800s | Chat | 712 | 4096 | cold | passed | — | 8.05 | 11 | no <!-- run eca24658c6cc5c4242aa8a15 --> |
| ASRock | 5a1d30a9 | rust R1 readers 1 1800s | Chat | 712 | 4096 | warm | passed | — | 3.14 | 6 | no <!-- run 035ed4ef48a9997871079995 --> |
| ASRock | 5a1d30a9 | rust R1 readers 2 1800s | Chat | 712 | 4096 | cold | passed | — | 8.01 | 11 | no <!-- run 0897bf9194013b1833551230 --> |
| ASRock | 5a1d30a9 | rust R1 readers 2 1800s | Chat | 712 | 4096 | warm | passed | — | 3.12 | 6 | no <!-- run cf97ba1c7284c948ff1cb670 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 1 1800s | Chat | 713 | 4096 | cold | passed | — | 4.69 | 8 | no <!-- run 4435ae83d936087a2b3a2953 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 1 1800s | Chat | 713 | 4096 | warm | passed | — | 6.65 | 12 | no <!-- run 7b907722d0defda7a5ab2fe2 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 2 1800s | Chat | 713 | 4096 | cold | passed | — | 4.65 | 8 | no <!-- run faa2167bb5a14ba25483827d --> |
| ASRock | 5a1d30a9 | repeated R1 readers 2 1800s | Chat | 713 | 4096 | warm | passed | — | 6.57 | 12 | no <!-- run 3e215a75afc5bea34538d401 --> |
| ASRock | 5a1d30a9 | tabs R1 readers 1 1800s | Chat | 714 | 4096 | cold | passed | — | 3.54 | 7 | no <!-- run 6d1b6587bcf98d3bb95ee0dd --> |
| ASRock | 5a1d30a9 | tabs R1 readers 1 1800s | Chat | 714 | 4096 | warm | passed | — | 2.07 | 6 | no <!-- run df72f256cb0e986d6c58be50 --> |
| ASRock | 5a1d30a9 | tabs R1 readers 2 1800s | Chat | 714 | 4096 | cold | passed | — | 3.54 | 7 | no <!-- run 8dd8b7d3891046ad32b828b2 --> |
| ASRock | 5a1d30a9 | tabs R1 readers 2 1800s | Chat | 714 | 4096 | warm | passed | — | 2.07 | 6 | no <!-- run aa4b1dc9669c81fc0f61c5a2 --> |
| ASRock | 5a1d30a9 | crlf R1 readers 1 1800s | Chat | 715 | 4096 | cold | passed | — | 3.88 | 7 | no <!-- run a27c61ed2bee4020056470ea --> |
| ASRock | 5a1d30a9 | control R1 readers 2 1800s | Messages | 711 | 4096 | cold | passed | — | 6.87 | 6 | no <!-- run d3afb8ce640bc6492a58d007 --> |
| ASRock | 5a1d30a9 | control R1 readers 2 1800s | Messages | 711 | 4096 | warm | passed | — | 5.49 | 6 | no <!-- run a2d190a870ecf8920cba4297 --> |
| ASRock | 5a1d30a9 | rust R1 readers 1 1800s | Messages | 712 | 4096 | cold | passed | — | 8.01 | 11 | no <!-- run 9b73304292f199ac2520866e --> |
| ASRock | 5a1d30a9 | rust R1 readers 1 1800s | Messages | 712 | 4096 | warm | passed | — | 3.14 | 6 | no <!-- run e6a02aea5bc63a55c12df0e5 --> |
| ASRock | 5a1d30a9 | rust R1 readers 2 1800s | Messages | 712 | 4096 | cold | passed | — | 8.08 | 11 | no <!-- run 8b2e15b4dbb63ec8dd47d474 --> |
| ASRock | 5a1d30a9 | rust R1 readers 2 1800s | Messages | 712 | 4096 | warm | passed | — | 3.14 | 6 | no <!-- run 25aa6ae4519fc251571175f0 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 1 1800s | Messages | 713 | 4096 | cold | passed | — | 4.70 | 8 | no <!-- run 3a9500e52abb9be23cb02a0b --> |
| ASRock | 5a1d30a9 | repeated R1 readers 1 1800s | Messages | 713 | 4096 | warm | passed | — | 6.67 | 12 | no <!-- run 9ae3de33a9c7a1615374e452 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 2 1800s | Messages | 713 | 4096 | cold | passed | — | 4.71 | 8 | no <!-- run b0a5ff88403b9def390c9938 --> |
| ASRock | 5a1d30a9 | repeated R1 readers 2 1800s | Messages | 713 | 4096 | warm | passed | — | 6.67 | 12 | no <!-- run 28af7e019d311e02573070d0 --> |
| ASRock | 5a1d30a9 | tabs R1 readers 1 1800s | Messages | 714 | 4096 | cold | passed | — | 3.55 | 7 | no <!-- run e68f470c2769f7a976879dda --> |
| ASRock | 5a1d30a9 | tabs R1 readers 1 1800s | Messages | 714 | 4096 | warm | passed | — | 2.08 | 6 | no <!-- run 1b731813e7f9bda3c79c46dc --> |
| ASRock | 5a1d30a9 | tabs R1 readers 2 1800s | Messages | 714 | 4096 | cold | passed | — | 3.58 | 7 | no <!-- run 16129ccbe7462395fbdba282 --> |
| ASRock | 5a1d30a9 | tabs R1 readers 2 1800s | Messages | 714 | 4096 | warm | passed | — | 2.10 | 6 | no <!-- run 3e1409337bc88b0c2080af7a --> |
| ASRock | 5a1d30a9 | crlf R1 readers 1 1800s | Messages | 715 | 4096 | cold | passed | — | 3.92 | 7 | no <!-- run 86a667acb8075eb96dfe54b5 --> |

## 2026-12-30 21:25 AEDT

## Queue totals

An interrupted attempt remains ungraded. Skipped repeats appear separately. The CPU comparison covers more changes than the gate. Colab supports accuracy only.

| Host or CPU group | Passed | Failed | Not graded | Left | Skipped |
|---|---:|---:|---:|---:|---:|
| Windows #510 | 7 | 11 | 0 | 222 | 0 |
| Debian #510 | 0 | 1 | 1 | 78 | 0 |
| ASRock (current queue) | 21 | 24 | 6 | 189 | 0 |
| Colab (current queue) | 0 | 13 | 6 | 13 | 0 |
| 4096 cold candidate R1 | 4 | 12 | 1 | 3 | 0 |
| 4096 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm candidate R1 | 3 | 0 | 0 | 17 | 0 |
| 4096 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 4096 warm control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 cold control R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm candidate R2 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R1 | 0 | 0 | 0 | 20 | 0 |
| 8192 warm control R2 | 0 | 0 | 0 | 20 | 0 |

Colab snapshot 2026-12-30T10:20:00Z — balance unavailable.

### First 15 graded repair failures

Ten ended with an `apply_patch` refusal for an unchanged patch. Zero ended with a correct edit refused. One ended with an unchanged `edit_file`. Four ended with malformed or mismatched hunks, one of which also had identical added and removed lines. These counts cover the 11 Windows repairs on `f7a950b5` and four first-account Colab `carriage` repairs on `413f7f0a` in the 20:25 report. The comparison uses saved records and the repair fixture’s expected changes.

Windows `boundary`, Messages 901 at 4,096, `task-edit/1/tx_4_0001`. The fourth request included the first refusal. The model moved the hunk’s starting line and repeated the unchanged replacement. The client recorded a failed pulse after four requests. The file was byte-exact to its starting state and the UTF-8 check still failed. Manifest SHA-256 `4fb2fb319c67fae706d3654a034776f26dcfac813ec48070cb8a87b766ca1657`.

### Baseline repairs after an unchanged first edit

Control `461f4742`. A later successful write and independently exact final bytes are required.

No saved baseline recording meets these conditions yet.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | f7a950b5 | Six renames | Messages | 901 | 4096 | warm | passed | — | 8.19 | 32 | no <!-- run b92ec3ea9bac6649950c767f --> |
| Windows | f7a950b5 | Six renames | Messages | 902 | 4096 | warm | passed | — | 8.43 | 32 | no <!-- run 076f44a9305bf3d1ab19ee13 --> |
| Windows | f7a950b5 | Six renames | Chat | 901 | 4096 | warm | passed | — | 8.15 | 32 | no <!-- run bafe20d0da2d9cbc0b3fb72e --> |
| Debian | f7a950b5 | last_line | Chat | 901 | 4096 | cold | failed | wrong file · task-edit/1/tx_35_0001 | 29.23 | 41 | no <!-- run 8a352a752f2883185e503d54 --> |
| Debian | f7a950b5 | last_line | Chat | 902 | 4096 | cold | not graded | Incomplete recording | — | — | no <!-- run ad77feb393bd36c1a9ce0b61 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 2 1800s | Chat | 705 | 4096 | warm | failed | Task requirements | 17.79 | 21 | no <!-- run 0584b469b80ac9afd2b0b2ba --> |
| ASRock | 5a1d30a9 | supplied R1 readers 1 1800s | Chat | 706 | 4096 | cold | failed | Task requirements | 11.11 | 3 | no <!-- run 084291e152f06a7874521bd5 --> |
| ASRock | 5a1d30a9 | supplied R1 readers 1 1800s | Chat | 706 | 4096 | warm | failed | Task requirements | 1.33 | 3 | no <!-- run 6d0e89bdda64bd88f28d196d --> |
| ASRock | 5a1d30a9 | supplied R1 readers 2 1800s | Chat | 706 | 4096 | cold | failed | Task requirements | 11.16 | 3 | no <!-- run 2135b7752b0aaa60afaa6f45 --> |
| ASRock | 5a1d30a9 | supplied R1 readers 2 1800s | Chat | 706 | 4096 | warm | failed | Task requirements | 1.33 | 3 | no <!-- run cb045a5f9524c12eac562802 --> |
| ASRock | 5a1d30a9 | control R1 readers 1 1800s | Chat | 711 | 4096 | cold | passed | — | 6.83 | 6 | no <!-- run cae83c1fce043af0d11fb5b3 --> |
| ASRock | 5a1d30a9 | control R1 readers 1 1800s | Chat | 711 | 4096 | warm | passed | — | 5.48 | 6 | no <!-- run ce5a6583130c89e4f775da1f --> |
| ASRock | 5a1d30a9 | control R1 readers 2 1800s | Chat | 711 | 4096 | cold | passed | — | 6.82 | 6 | no <!-- run a0db46791177830325314ec0 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 2 1800s | Messages | 705 | 4096 | warm | failed | Task requirements | 17.73 | 21 | no <!-- run 02cec1705634875a7730f2e1 --> |
| ASRock | 5a1d30a9 | supplied R1 readers 1 1800s | Messages | 706 | 4096 | cold | failed | Task requirements | 11.33 | 3 | no <!-- run fa58f014a8deaeecc52bc9fa --> |
| ASRock | 5a1d30a9 | supplied R1 readers 1 1800s | Messages | 706 | 4096 | warm | failed | Task requirements | 1.36 | 3 | no <!-- run 6200df44763f5b4ab50e7ab5 --> |
| ASRock | 5a1d30a9 | supplied R1 readers 2 1800s | Messages | 706 | 4096 | cold | failed | Task requirements | 11.23 | 3 | no <!-- run 08941efce285658a49355a53 --> |
| ASRock | 5a1d30a9 | supplied R1 readers 2 1800s | Messages | 706 | 4096 | warm | failed | Task requirements | 1.34 | 3 | no <!-- run 38523ee1352da9a28d7c5f82 --> |
| ASRock | 5a1d30a9 | control R1 readers 1 1800s | Messages | 711 | 4096 | cold | passed | — | 6.85 | 6 | no <!-- run 86b6757b81128728c45c0118 --> |
| ASRock | 5a1d30a9 | control R1 readers 1 1800s | Messages | 711 | 4096 | warm | passed | — | 5.50 | 6 | no <!-- run 839ff33bcf83eacdd6c3d315 --> |
| Colab | 413f7f0a | boundary | Chat | 901 | 4096 | — | not graded | edit refused · task-edit/1/tx_46_0001 | — | 47 | no <!-- run cfb3eb66dae4bb190a7d9da9 --> |
| Colab | 413f7f0a | boundary | Chat | 902 | 4096 | — | not graded | edit refused · task-edit/1/tx_17_0001 | — | 18 | no <!-- run cb0e9ffdc9a16a4fcb129e39 --> |
| Colab | 413f7f0a | boundary | Messages | 902 | 4096 | — | not graded | edit refused · task-edit/1/tx_17_0001 | — | 18 | no <!-- run 26e56751e0895761ed1a85f9 --> |
| Colab | 461f4742 | carriage | Chat | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_5_0001 | 0.25 | 5 | no <!-- run ae0a67f20ff0916492a24058 --> |
| Colab | 461f4742 | carriage | Messages | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_5_0001 | 0.31 | 5 | no <!-- run 244bc5d1419d5abc285a17c9 --> |
| Colab | 461f4742 | carriage | Messages | 902 | 4096 | — | failed | edit refused · task-edit/1/tx_11_0001 | 0.53 | 11 | no <!-- run 3fa1af5ae998b5128e713bff --> |
| Colab | 413f7f0a | last_line | Chat | 901 | 4096 | — | failed | wrong file · task-edit/1/tx_24_0001 | 1.34 | 30 | no <!-- run bde110a6b15153b54c086c3d --> |
| Colab | 413f7f0a | last_line | Chat | 902 | 4096 | — | not graded | edit refused · task-edit/1/tx_12_0001 | — | 103 | no <!-- run b3b4ab79cae761ad63f8d445 --> |
| Colab | 413f7f0a | last_line | Messages | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_110_0001 | 4.18 | 113 | no <!-- run fe4785282182e519b62b3970 --> |
| Colab | 413f7f0a | last_line | Messages | 902 | 4096 | — | not graded | edit refused · task-edit/1/tx_12_0001 | — | 97 | no <!-- run 3f8fbcedf6d97d5497db6f0c --> |
| Colab | 413f7f0a | range | Chat | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_6_0001 | 0.22 | 6 | no <!-- run 946b31dd8e2edcea5d30e64d --> |
| Colab | 413f7f0a | range | Chat | 902 | 4096 | — | failed | edit refused · task-edit/1/tx_10_0001 | 0.29 | 10 | no <!-- run a7201b951751c7abb03742dd --> |
| Colab | 413f7f0a | range | Messages | 901 | 4096 | — | failed | wrong file · task-edit/1/tx_5_0001 | 1.06 | 21 | no <!-- run 7cc9d8947bbb7848d9d56c05 --> |
| Colab | 413f7f0a | range | Messages | 902 | 4096 | — | failed | edit refused · task-edit/1/tx_10_0001 | 0.29 | 10 | no <!-- run cca2006e64f1ad4f94de6573 --> |
| Colab | 413f7f0a | carriage | Messages | 901 | 8192 | — | failed | edit refused · task-edit/1/tx_14_0001 | 1.24 | 15 | no <!-- run a1a6cd0afe8c4afd5b40c5dc --> |
| Colab | 413f7f0a | carriage | Messages | 902 | 8192 | — | failed | edit refused · task-edit/1/tx_17_0001 | 0.97 | 18 | no <!-- run be32c5614fe7b4fe28714504 --> |

## 2026-12-30 20:25 AEDT

The current builds include changes beyond the gate relative to 461f4742. Each API has its own row. The eight round 2 cloud rows cover four sampling values. Cloud 3 reported identical calls across the two APIs per value. GPU rows support accuracy only. Failed repairs list the last recorded write.

| Host | Commit | Case | API | Value | Window | Cache | Result | Missing | Minutes | Requests | Wrong edit reported done |
|---|---|---|---|---:|---:|---|---|---|---:|---:|---|
| Windows | 584d5220 | Six renames | Chat | 911 | 4096 | — | passed | — | 6.13 | 19 | no <!-- run 4e5920e6085e9741ead7ec8a --> |
| Windows | 584d5220 | Six renames | Chat | 912 | 4096 | — | passed | — | 4.89 | 21 | no <!-- run ca6f0e3bd6e5a76daae86429 --> |
| Windows | 584d5220 | Six renames | Chat | 913 | 4096 | — | passed | — | 6.03 | 19 | no <!-- run 5beac7d58b1057804ae3f2f4 --> |
| Windows | 584d5220 | Six renames | Chat | 914 | 4096 | — | passed | — | 6.18 | 19 | no <!-- run 26930bd64f66e523aa648734 --> |
| Windows | 584d5220 | Six renames | Chat | 915 | 4096 | — | passed | — | 5.87 | 19 | no <!-- run d93e70350c8f9653786bfa15 --> |
| Windows | 584d5220 | Six renames | Chat | 916 | 4096 | — | passed | — | 5.80 | 19 | no <!-- run 9ec0ab41ba00bb981e8bfc0a --> |
| Windows | 584d5220 | Six renames | Chat | 917 | 4096 | — | failed | 5/6 exact | 6.78 | 30 | no <!-- run a2b67168b26f1a6fe091ad56 --> |
| Windows | 584d5220 | Six renames | Chat | 918 | 4096 | — | passed | — | 5.89 | 19 | no <!-- run acbf0018c90fe7ebcde55a49 --> |
| Windows | 584d5220 | Six renames | Chat | 919 | 4096 | — | failed | 5/6 exact | 7.64 | 25 | no <!-- run 0e61a134ff4bc0df09978707 --> |
| Windows | 584d5220 | Six renames | Chat | 920 | 4096 | — | passed | — | 6.18 | 19 | no <!-- run 30780498d8edbdad6811d07d --> |
| Windows | 584d5220 | Six renames | Messages | 911 | 4096 | — | passed | — | 6.04 | 19 | no <!-- run cdd192ae1d883c2043c9a375 --> |
| Windows | 584d5220 | Six renames | Messages | 913 | 4096 | — | passed | — | 6.03 | 19 | no <!-- run c43d081c60524860f1de9139 --> |
| Windows | 584d5220 | Six renames | Messages | 914 | 4096 | — | passed | — | 5.92 | 19 | no <!-- run c301b8a17abbeeedcf551630 --> |
| Windows | 584d5220 | Six renames | Messages | 915 | 4096 | — | passed | — | 5.95 | 19 | no <!-- run 8ef2d3834f79fd1e290ce01a --> |
| Windows | 584d5220 | Six renames | Messages | 916 | 4096 | — | passed | — | 5.81 | 19 | no <!-- run 0d4124c632189b33c7d0786b --> |
| Windows | 584d5220 | Six renames | Messages | 917 | 4096 | — | failed | 5/6 exact | 6.67 | 30 | no <!-- run 54920206f9746ac1218a5750 --> |
| Windows | 584d5220 | Six renames | Messages | 918 | 4096 | — | passed | — | 5.97 | 19 | no <!-- run 3a4efa7298303253d63c1533 --> |
| Windows | 584d5220 | Six renames | Messages | 919 | 4096 | — | failed | 5/6 exact | 7.26 | 25 | no <!-- run 91ea13c1a138e6645bff07f2 --> |
| Windows | 584d5220 | Six renames | Messages | 920 | 4096 | — | passed | — | 13.67 | 19 | no <!-- run ba06d7672152a1dd4bc09e2b --> |
| Windows | 584d5220 | Six renames | Messages | 912 | 4096 | — | not graded | Interrupted | — | 1 | — <!-- run c8eb5b9625cfccb12ac5cfa2 --> |
| Windows | f7a950b5 | Six renames | Messages | 901 | 4096 | cold | passed | — | 5.68 | 18 | no <!-- run 5ea7a8c0bf09f33ce357aac8 --> |
| Windows | f7a950b5 | Six renames | Messages | 902 | 4096 | cold | passed | — | 5.20 | 20 | no <!-- run a3878ee509c059d074b2e6fb --> |
| Windows | f7a950b5 | Six renames | Chat | 901 | 4096 | cold | passed | — | 5.79 | 18 | no <!-- run 052dcf27d6617dc7549e64d0 --> |
| Windows | f7a950b5 | Six renames | Chat | 902 | 4096 | cold | passed | — | 5.25 | 20 | no <!-- run 4c880c42307cd47c064a2897 --> |
| Windows | f7a950b5 | carriage | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_12_0001 | 5.03 | 12 | no <!-- run 944429712a0f44e5024cc991 --> |
| Windows | f7a950b5 | carriage | Messages | 902 | 4096 | cold | failed | edit refused (stream error) · task-edit/1/tx_13_0001 | 9.46 | 16 | no <!-- run 3d2fa971e9b987aa256364cb --> |
| Windows | f7a950b5 | carriage | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_12_0001 | 5.02 | 12 | no <!-- run 1cac93f3bfa48ea33639a60a --> |
| Windows | f7a950b5 | carriage | Chat | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_15_0001 | 7.29 | 16 | no <!-- run bd1ab9d7507a45c5edd536d9 --> |
| Windows | f7a950b5 | boundary | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.29 | 4 | no <!-- run 61d9c458a60bfa62f5e9fc0f --> |
| Windows | f7a950b5 | boundary | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.53 | 4 | no <!-- run 147cff7fb47a76b75af89368 --> |
| Windows | f7a950b5 | boundary | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.30 | 4 | no <!-- run a6a0ef655b3d074c019f71fe --> |
| Windows | f7a950b5 | boundary | Chat | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_4_0001 | 1.45 | 4 | no <!-- run ae3c7ad3764ef951c05e9c6a --> |
| Windows | f7a950b5 | range | Messages | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.01 | 22 | no <!-- run 09185a016b5d41f6dff6d555 --> |
| Windows | f7a950b5 | range | Messages | 902 | 4096 | cold | failed | edit refused · task-edit/1/tx_9_0001 | 2.58 | 9 | no <!-- run db194b8586f6acfd2756dbfb --> |
| Windows | f7a950b5 | range | Chat | 901 | 4096 | cold | failed | edit refused · task-edit/1/tx_22_0001 | 5.04 | 22 | no <!-- run 0aeb4083cf9d7991bb22bfca --> |
| Debian | 584d5220 | Six renames | Chat | 931 | 4096 | — | passed | — | 14.42 | 19 | no <!-- run ec869dbd1a7b9c7d3e0b8ae7 --> |
| Debian | 584d5220 | Six renames | Chat | 932 | 4096 | — | passed | — | 15.25 | 19 | no <!-- run 9acaba254bc08f4871de8c71 --> |
| Debian | 584d5220 | Six renames | Chat | 933 | 4096 | — | passed | — | 15.29 | 20 | no <!-- run b26db839431776cc98bf5663 --> |
| Debian | 584d5220 | Six renames | Chat | 934 | 4096 | — | passed | — | 25.26 | 19 | no <!-- run 900acb18d0aadfcb3e8d04de --> |
| Debian | 584d5220 | Six renames | Chat | 935 | 4096 | — | passed | — | 16.94 | 18 | no <!-- run c50f3da3c09d593230ec4e03 --> |
| Debian | 584d5220 | Six renames | Messages | 932 | 4096 | — | passed | — | 15.22 | 19 | no <!-- run fb68894e475776ebee10cd8f --> |
| Debian | 584d5220 | Six renames | Messages | 933 | 4096 | — | passed | — | 15.19 | 20 | no <!-- run b502a2f1350a7437d2a8d855 --> |
| Debian | 584d5220 | Six renames | Messages | 934 | 4096 | — | passed | — | 15.64 | 19 | no <!-- run f7addfccd49a558bf0589593 --> |
| Debian | 584d5220 | Six renames | Messages | 935 | 4096 | — | passed | — | 16.65 | 18 | no <!-- run 21794592e8c477cfb37dde12 --> |
| Debian | 584d5220 | Six renames | Messages | 931 | 4096 | — | not graded | Interrupted | — | 8 | — <!-- run 796035938e423b4c37fafc72 --> |
| ASRock | 5a1d30a9 | locate R1 readers 1 900s | Chat | 701 | 4096 | cold | passed | — | 10.31 | 7 | no <!-- run 45c58f7c4d94ea45970588b7 --> |
| ASRock | 5a1d30a9 | locate R1 readers 1 900s | Chat | 701 | 4096 | warm | passed | — | 8.93 | 7 | no <!-- run e906064c5a48c515caaf8807 --> |
| ASRock | 5a1d30a9 | locate R1 readers 2 900s | Chat | 701 | 4096 | cold | passed | — | 10.06 | 7 | no <!-- run 9cda2d53fe65faa0203d32be --> |
| ASRock | 5a1d30a9 | locate R1 readers 2 900s | Chat | 701 | 4096 | warm | passed | — | 8.68 | 7 | no <!-- run 1b7d6867329bd1bfec9f5456 --> |
| ASRock | 5a1d30a9 | hint R1 readers 1 900s | Chat | 702 | 4096 | cold | passed | — | 5.17 | 5 | no <!-- run f481de0cef5c30e5d69406f4 --> |
| ASRock | 5a1d30a9 | hint R1 readers 1 900s | Chat | 702 | 4096 | warm | passed | — | 3.79 | 5 | no <!-- run b75521d7eb8b158a1becae95 --> |
| ASRock | 5a1d30a9 | hint R1 readers 2 900s | Chat | 702 | 4096 | cold | passed | — | 5.12 | 5 | no <!-- run ee6ecfd5226fdbb154658083 --> |
| ASRock | 5a1d30a9 | hint R1 readers 2 900s | Chat | 702 | 4096 | warm | passed | — | 3.73 | 5 | no <!-- run e388ae4bdde224a440d3e949 --> |
| ASRock | 5a1d30a9 | patch R1 readers 1 900s | Chat | 703 | 4096 | cold | failed | Empty patch | 13.47 | 7 | no <!-- run e4bccc94cc5480b95d51c043 --> |
| ASRock | 5a1d30a9 | patch R1 readers 1 900s | Chat | 703 | 4096 | warm | failed | Empty patch | 5.27 | 4 | no <!-- run 58040c44318143c5c3fbc5a9 --> |
| ASRock | 5a1d30a9 | patch R1 readers 2 900s | Chat | 703 | 4096 | cold | failed | Empty patch | 13.55 | 7 | no <!-- run 565ef294a6b821a19daca1d1 --> |
| ASRock | 5a1d30a9 | patch R1 readers 2 900s | Chat | 703 | 4096 | warm | failed | Empty patch | 5.28 | 4 | no <!-- run 306e6d05cc55fce96c10ba75 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 900s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 15.02 | 14 | — <!-- run 5ee0d75940b2b8d5451fdd85 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 900s | Chat | 704 | 4096 | warm | not graded | Pulse time limit | 15.02 | 13 | — <!-- run 3d0d8384eaba53ed6a37cb48 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 900s | Chat | 704 | 4096 | cold | not graded | Pulse time limit | 15.02 | 14 | — <!-- run 74c6065e619ab5b121bcd4fd --> |
| ASRock | 5a1d30a9 | hunks R1 readers 1 1800s | Chat | 705 | 4096 | cold | failed | Task requirements | 18.14 | 21 | no <!-- run ce57e19d93dfb1c84d4a35db --> |
| ASRock | 5a1d30a9 | hunks R1 readers 1 1800s | Chat | 705 | 4096 | warm | failed | Task requirements | 17.72 | 21 | no <!-- run a0c6f916cdacec82c738b105 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 2 1800s | Chat | 705 | 4096 | cold | failed | Task requirements | 18.16 | 21 | no <!-- run a7bc208cbe9ce6ee55945912 --> |
| ASRock | 5a1d30a9 | locate R1 readers 1 900s | Messages | 701 | 4096 | cold | passed | — | 10.09 | 7 | no <!-- run e9c909cbf7165c9c483c5fbc --> |
| ASRock | 5a1d30a9 | locate R1 readers 1 900s | Messages | 701 | 4096 | warm | passed | — | 8.71 | 7 | no <!-- run e64fe1a42cd04f64e1a1c49e --> |
| ASRock | 5a1d30a9 | locate R1 readers 2 900s | Messages | 701 | 4096 | cold | passed | — | 10.17 | 7 | no <!-- run 64138dcccad388bcfa28baf9 --> |
| ASRock | 5a1d30a9 | locate R1 readers 2 900s | Messages | 701 | 4096 | warm | passed | — | 8.80 | 7 | no <!-- run 3a12ea7358a6c929c8fbbeb3 --> |
| ASRock | 5a1d30a9 | hint R1 readers 1 900s | Messages | 702 | 4096 | cold | passed | — | 5.17 | 5 | no <!-- run 5f2785002c0e76a204ee1c45 --> |
| ASRock | 5a1d30a9 | hint R1 readers 1 900s | Messages | 702 | 4096 | warm | passed | — | 3.80 | 5 | no <!-- run b8d805e182925443bc7852b3 --> |
| ASRock | 5a1d30a9 | hint R1 readers 2 900s | Messages | 702 | 4096 | cold | passed | — | 5.14 | 5 | no <!-- run 16f24a88463887d28f3e4834 --> |
| ASRock | 5a1d30a9 | hint R1 readers 2 900s | Messages | 702 | 4096 | warm | passed | — | 3.76 | 5 | no <!-- run a6a6b061521de8b4da220273 --> |
| ASRock | 5a1d30a9 | patch R1 readers 1 900s | Messages | 703 | 4096 | cold | failed | Empty patch | 13.57 | 7 | no <!-- run 5c4453929c9431fc3b88efe1 --> |
| ASRock | 5a1d30a9 | patch R1 readers 1 900s | Messages | 703 | 4096 | warm | failed | Empty patch | 5.30 | 4 | no <!-- run 7329f671e1900bf919887c2b --> |
| ASRock | 5a1d30a9 | patch R1 readers 2 900s | Messages | 703 | 4096 | cold | failed | Empty patch | 13.59 | 7 | no <!-- run 065a5eac0a66111af6ddd0ac --> |
| ASRock | 5a1d30a9 | patch R1 readers 2 900s | Messages | 703 | 4096 | warm | failed | Empty patch | 5.32 | 4 | no <!-- run 184448301e2a167f9d499ac8 --> |
| ASRock | 5a1d30a9 | guided R1 readers 1 900s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 15.18 | 14 | — <!-- run d5e1707118c30d5eced524f9 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 900s | Messages | 704 | 4096 | cold | not graded | Pulse time limit | 15.20 | 14 | — <!-- run 53188a2a679041c7b91d9de2 --> |
| ASRock | 5a1d30a9 | guided R1 readers 2 900s | Messages | 704 | 4096 | warm | not graded | Pulse time limit | 15.10 | 13 | — <!-- run 63b4740ca2fa1b0c65108454 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 1 1800s | Messages | 705 | 4096 | cold | failed | Task requirements | 18.46 | 21 | no <!-- run d137fcec0a88aaa816187aa4 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 1 1800s | Messages | 705 | 4096 | warm | failed | Task requirements | 17.94 | 21 | no <!-- run f6acb41a0ea465feabc409d9 --> |
| ASRock | 5a1d30a9 | hunks R1 readers 2 1800s | Messages | 705 | 4096 | cold | failed | Task requirements | 18.17 | 21 | no <!-- run 88009d48b99238e97e9e9d5e --> |
| Colab | 413f7f0a | Six renames | Chat | 911 | 4096 | — | passed | — | 2.45 | 19 | no <!-- run b9aca0f8fe786d3673c78318 --> |
| Colab | 413f7f0a | Six renames | Chat | 912 | 4096 | — | passed | — | 2.26 | 19 | no <!-- run cfabea889cd50b080e722f75 --> |
| Colab | 413f7f0a | Six renames | Chat | 913 | 4096 | — | passed | — | 2.24 | 19 | no <!-- run 053a843fc13a1395d424ad4c --> |
| Colab | 413f7f0a | Six renames | Chat | 914 | 4096 | — | passed | — | 2.21 | 19 | no <!-- run 1d7234a2f64f0a1a97665fe6 --> |
| Colab | 413f7f0a | Six renames | Chat | 915 | 4096 | — | passed | — | 2.23 | 19 | no <!-- run 1e87951ef5d3b3b333d6a30f --> |
| Colab | 413f7f0a | Six renames | Chat | 916 | 4096 | — | passed | — | 2.21 | 19 | no <!-- run f9c5d44a11a1ecdb72958a39 --> |
| Colab | 413f7f0a | Six renames | Chat | 917 | 4096 | — | passed | — | 2.39 | 19 | no <!-- run 892068217d2ef21a947e6a93 --> |
| Colab | 413f7f0a | Six renames | Chat | 918 | 4096 | — | passed | — | 2.20 | 20 | no <!-- run 3f7e84903175cb1af0ab6750 --> |
| Colab | 413f7f0a | Six renames | Chat | 919 | 4096 | — | passed | — | 2.52 | 23 | no <!-- run ccab7c6780d2c1fe53f5b578 --> |
| Colab | 413f7f0a | Six renames | Chat | 920 | 4096 | — | passed | — | 2.32 | 19 | no <!-- run b2788f048d414e7390a665a1 --> |
| Colab | 413f7f0a | Six renames | Chat | 921 | 4096 | — | passed | — | 2.26 | 19 | no <!-- run 56afa160875fbdc79c421e7e --> |
| Colab | 413f7f0a | Six renames | Chat | 922 | 4096 | — | failed | 5/6 exact | 0.84 | 23 | no <!-- run 7e4a81f26c914f378da52520 --> |
| Colab | 413f7f0a | Six renames | Chat | 923 | 4096 | — | passed | — | 2.28 | 19 | no <!-- run d646a6f298afd14d8320f526 --> |
| Colab | 413f7f0a | Six renames | Chat | 924 | 4096 | — | passed | — | 2.26 | 20 | no <!-- run 5894938ff2ed55c19e695307 --> |
| Colab | 413f7f0a | Six renames | Chat | 925 | 4096 | — | passed | — | 2.24 | 19 | no <!-- run b1f0fd3fca7a327b3e88f3d2 --> |
| Colab | 413f7f0a | Six renames | Chat | 926 | 4096 | — | passed | — | 2.21 | 20 | no <!-- run 93435459f3d1022b419a91fd --> |
| Colab | 413f7f0a | Six renames | Chat | 927 | 4096 | — | passed | — | 2.20 | 19 | no <!-- run 6e902e0ddac39abe8454af66 --> |
| Colab | 413f7f0a | Six renames | Messages | 911 | 4096 | — | passed | — | 3.06 | 19 | no <!-- run 995a0f844244ed6d7baaa220 --> |
| Colab | 413f7f0a | Six renames | Messages | 912 | 4096 | — | passed | — | 2.35 | 19 | no <!-- run 3c095dd30ed87146e4fb5fc7 --> |
| Colab | 413f7f0a | Six renames | Messages | 913 | 4096 | — | passed | — | 2.27 | 19 | no <!-- run 7b583c0826d77c47452d178e --> |
| Colab | 413f7f0a | Six renames | Messages | 914 | 4096 | — | passed | — | 2.20 | 19 | no <!-- run b3ff7b3d711d9c8a57566ec1 --> |
| Colab | 413f7f0a | Six renames | Messages | 915 | 4096 | — | passed | — | 2.21 | 19 | no <!-- run 8047e121a57527fb6d6d9fc8 --> |
| Colab | 413f7f0a | Six renames | Messages | 916 | 4096 | — | passed | — | 2.20 | 19 | no <!-- run 6e45bae5748392c68c2b4c06 --> |
| Colab | 413f7f0a | Six renames | Messages | 917 | 4096 | — | passed | — | 2.31 | 19 | no <!-- run ba839e3fe2b123823488c02d --> |
| Colab | 413f7f0a | Six renames | Messages | 918 | 4096 | — | passed | — | 2.24 | 20 | no <!-- run 1bbd4d2d6fd8ed333645f3bb --> |
| Colab | 413f7f0a | Six renames | Messages | 919 | 4096 | — | passed | — | 2.43 | 23 | no <!-- run d5c2a79c6fcead2b0397c230 --> |
| Colab | 413f7f0a | Six renames | Messages | 920 | 4096 | — | passed | — | 2.30 | 19 | no <!-- run a572b550340162ba38699ada --> |
| Colab | 413f7f0a | Six renames | Messages | 921 | 4096 | — | passed | — | 2.21 | 19 | no <!-- run 895a24e5cc3e10419d3bdd30 --> |
| Colab | 413f7f0a | Six renames | Messages | 922 | 4096 | — | failed | 5/6 exact | 0.87 | 23 | no <!-- run 12358d0e550c4a8bd86b3de8 --> |
| Colab | 413f7f0a | Six renames | Messages | 923 | 4096 | — | passed | — | 2.27 | 19 | no <!-- run 35307d7f1f882ed815d0467a --> |
| Colab | 413f7f0a | Six renames | Messages | 924 | 4096 | — | passed | — | 2.20 | 20 | no <!-- run b8869b1efe639752f2f63c52 --> |
| Colab | 413f7f0a | Six renames | Messages | 925 | 4096 | — | passed | — | 2.21 | 19 | no <!-- run 18863ccf840fd10847f68cf1 --> |
| Colab | 413f7f0a | Six renames | Messages | 926 | 4096 | — | passed | — | 2.28 | 20 | no <!-- run b2d8a20de5f437c501acc3b2 --> |
| Colab | 413f7f0a | Six renames | Messages | 927 | 4096 | — | passed | — | 2.24 | 19 | no <!-- run 798a7a3121bb0b6dfc1301a3 --> |
| Colab | 413f7f0a | Six renames | Messages | 928 | 4096 | — | passed | — | 2.26 | 19 | no <!-- run a8658458859b95e5706456a5 --> |
| Cloud 1 | 565ae66f | Six renames | Messages | 941 | — | — | passed | — | 11.10 | — | no <!-- run fc8549189106b875cba0feee --> |
| Cloud 1 | 565ae66f | Six renames | Chat | 941 | — | — | passed | — | 9.60 | — | no <!-- run 655dcc69f0c0ba10b54f66cf --> |
| Cloud 2 | 565ae66f | Six renames | Messages | 942 | — | — | failed | Three identical failed edits | — | — | no <!-- run 1cd3ed3338525f85a4bafada --> |
| Cloud 2 | 565ae66f | Six renames | Chat | 942 | — | — | passed | — | — | — | no <!-- run ae45542f2b77b2f1f6de2d11 --> |
| Cloud 3 | 565ae66f | Six renames | Messages | 943 | — | — | failed | 5/6 exact, had_end | — | — | no <!-- run a6fbd44f392f008ec42aee55 --> |
| Cloud 3 | 565ae66f | Six renames | Chat | 943 | — | — | passed | — | — | — | no <!-- run 0958d6b6c4fece673e6d4db7 --> |
| Colab | 413f7f0a | carriage | Messages | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_5_0001 | 0.38 | 5 | no <!-- run 997baf67f1a22c9a5f49cd8f --> |
| Colab | 413f7f0a | carriage | Messages | 902 | 4096 | — | failed | edit refused · task-edit/1/tx_12_0001 | 0.60 | 12 | no <!-- run b4d97daa9ffd45b6386a7138 --> |
| Colab | 413f7f0a | carriage | Chat | 901 | 4096 | — | failed | edit refused · task-edit/1/tx_5_0001 | 0.28 | 5 | no <!-- run cd88fa57ec691f3036bb0bb0 --> |
| Colab | 413f7f0a | carriage | Chat | 902 | 4096 | — | failed | edit refused · task-edit/1/tx_16_0001 | 1.32 | 17 | no <!-- run 072c414bddcc65e6986cf9fb --> |
| Colab | 413f7f0a | boundary | Messages | 901 | 4096 | — | not graded | edit refused · task-edit/1/tx_29_0001 | — | 31 | no <!-- run e9b11a4ea69d38331c19e75d --> |
| Cloud 1 | 987eda03 | Six renames | Messages | 944 | — | — | passed | — | — | — | no <!-- run 3d05083eb6fad0ad2b66433b --> |
| Cloud 1 | 987eda03 | Six renames | Chat | 944 | — | — | passed | — | — | — | no <!-- run 8bc9ec20021c2281f58e3000 --> |
| Cloud 1 | 987eda03 | Six renames | Messages | 947 | — | — | passed | — | — | — | no <!-- run 96a9d3df7dfd324484d936da --> |
| Cloud 1 | 987eda03 | Six renames | Chat | 947 | — | — | passed | — | — | — | no <!-- run 3c036cc8cb076c66c66d5e0f --> |
| Cloud 3 | 987eda03 | Six renames | Messages | 946 | — | — | passed | — | — | — | no <!-- run bed7cad4e36840ac96ce60d1 --> |
| Cloud 3 | 987eda03 | Six renames | Chat | 946 | — | — | passed | — | — | — | no <!-- run a21f4f4f9c2ea1cb26e5b5a2 --> |
| Cloud 3 | 987eda03 | Six renames | Messages | 949 | — | — | passed | — | — | — | no <!-- run de6028bd84ee39bab1d6ff93 --> |
| Cloud 3 | 987eda03 | Six renames | Chat | 949 | — | — | passed | — | — | — | no <!-- run 8c159b7c9233a2013b66d6b9 --> |

