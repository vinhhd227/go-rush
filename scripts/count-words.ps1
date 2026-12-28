# Makes crates/engine/data/en.txt and vi.txt, see README.md there. Run with PowerShell 7. Downloads
# about 400 MB into -Folder, unless the files are there already.
param([string]$Folder = "$([IO.Path]::GetTempPath())gorush-words")
$ErrorActionPreference = 'Stop'
$data = "$(Split-Path $PSScriptRoot)/crates/engine/data"
# Git for Windows brings bzip2 and gzip
if ($IsWindows) { $env:PATH += ";$env:ProgramFiles\Git\usr\bin" }
$sources = @{
    'eng.tsv.bz2'       = 'https://downloads.tatoeba.org/exports/per_language/eng/eng_sentences.tsv.bz2'
    'vie.tsv.bz2'       = 'https://downloads.tatoeba.org/exports/per_language/vie/vie_sentences.tsv.bz2'
    'wikimedia.txt.gz'  = 'https://object.pouta.csc.fi/OPUS-wikimedia/v20230407/mono/vi.txt.gz'
    'WikiMatrix.txt.gz' = 'https://object.pouta.csc.fi/OPUS-WikiMatrix/v1/mono/vi.txt.gz'
}
New-Item -ItemType Directory -Force $Folder | Out-Null
foreach ($name in $sources.Keys) {
    $file = "$Folder/$name"
    if (Test-Path ($file -replace '\.\w+$')) { continue }
    Invoke-WebRequest $sources[$name] -OutFile $file
    $tool = if ($name.EndsWith('.bz2')) { 'bzip2' } else { 'gzip' }
    & $tool -d -f $file
    if ($LASTEXITCODE) { throw "Could not unpack $name" }
}

Add-Type @"
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

public static class Words
{
    const string Marked = "ăâđêôơưáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ";
    // So that names of other countries stay out
    static readonly Regex Syllable = new Regex("^(b|ch?|d|đ|gh?|gi|h|kh?|l|m|ngh?|nh?|ph?|qu|r|s|th?|tr|v|x)?[aeiouy]{1,3}(ch?|k|m|ng?|nh|p|t)?$");
    // Ends of words that Wikipedia has cut in two
    static readonly string[] Fragments = { "ưởng", "ượng", "ường", "ược", "ười", "ưới" };
    // Each per million words. Below the first a Vietnamese word is most likely a mistake, below
    // the second it is rare.
    const double Known = 0.3, Common = 1, Unmarked = 20;
    // Wikipedia is much longer, but nobody chats like that
    const int TatoebaWeight = 20;

    static bool Ascii(string word) { return word.All(c => c < 128); }

    static bool IsSyllable(string word)
    {
        var plain = word.Replace('đ', 'd').Normalize(NormalizationForm.FormD).Where(c => char.GetUnicodeCategory(c) != System.Globalization.UnicodeCategory.NonSpacingMark);
        return Syllable.IsMatch(new string(plain.ToArray()));
    }

    static long Count(string file, Dictionary<string, int> counts, int weight, bool vietnamese)
    {
        long total = 0;
        var word = new StringBuilder();
        foreach (var line in File.ReadLines(file))
        {
            var text = line.Substring(line.LastIndexOf('\t') + 1).Normalize(NormalizationForm.FormC).ToLowerInvariant();
            // Wikipedia quotes other languages
            if (vietnamese && text.Count(c => Marked.IndexOf(c) >= 0) * 8 < text.Length) continue;
            foreach (var c in text + " ")
            {
                if (char.IsLetter(c)) { word.Append(c); continue; }
                if (word.Length == 0) continue;
                int count;
                counts.TryGetValue(word.ToString(), out count);
                counts[word.ToString()] = count + weight;
                word.Clear();
                total++;
            }
        }
        return total;
    }

    static void Write(string file, IEnumerable<KeyValuePair<string, double>> words)
    {
        var lines = words.OrderBy(w => w.Key, StringComparer.Ordinal)
            .Select(w => w.Key + " " + (w.Value < Common ? 0 : (int)Math.Round(w.Value)));
        File.WriteAllText(file, string.Join("\n", lines) + "\n");
    }

    public static void Make(string folder, string data)
    {
        var counts = new Dictionary<string, int>();
        double total = Count(folder + "/eng.tsv", counts, 1, false) / 1e6;
        var english = counts.Where(w => w.Value >= 5 && Ascii(w.Key) && (w.Key.Length > 1 || w.Key == "a" || w.Key == "i"))
            .ToDictionary(w => w.Key, w => Math.Max(1, w.Value / total));
        Write(data + "/en.txt", english);

        counts = new Dictionary<string, int>();
        total = (Count(folder + "/wikimedia.txt", counts, 1, true) + Count(folder + "/WikiMatrix.txt", counts, 1, true)
            + Count(folder + "/vie.tsv", counts, TatoebaWeight, true)) / 1e6;
        double other;
        Write(data + "/vi.txt", counts.ToDictionary(w => w.Key, w => w.Value / total)
            .Where(w => w.Key.Length <= 7 && (Ascii(w.Key)
                ? w.Value > Unmarked && w.Value > (english.TryGetValue(w.Key, out other) ? other : 0)
                : w.Value >= Known && !Fragments.Contains(w.Key) && IsSyllable(w.Key) && w.Key.All(c => c < 128 || Marked.IndexOf(c) >= 0))));
    }
}
"@
[Words]::Make($Folder, $data)
Get-ChildItem $data -Filter *.txt | ForEach-Object { "$($_.Name): $((Get-Content $_).Count) words" }
