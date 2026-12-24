#!/usr/bin/env perl
# A Stop hook: returns at once, and leaves a child that reads the transcript every 10 ms for 4 s
# and writes each change of its last uuid line: ms since the hook fired, the line's kind, its uuid.
use strict; use warnings; use Time::HiRes qw(time sleep); use JSON::PP;
my $t0 = time; my $in = decode_json(join '', <STDIN>);
my ($path, $log) = ($in->{transcript_path}, $ARGV[0]);
my $held = last_line($path);  # while claude waits for the hook
exit 0 if fork;
close STDIN; close STDOUT; close STDERR;
open my $o, '>>', $log or die; $o->autoflush(1);
printf $o "stop %.3f reply=%s\n  in the hook: %s\n", $t0, encode_json([$in->{last_assistant_message} // '']), $held;
sub last_line {
  open my $f, '<', $_[0] or return 'no file'; my @l = <$f>;
  for my $l (reverse @l) { my $d = eval { decode_json($l) } or next; next unless $d->{uuid};
    my $c = $d->{message}{content}; return "$d->{type} " . (ref $c ? substr(encode_json($c), 0, 160) : ($d->{attachment}{type} // $d->{subtype} // '')) . " $d->{uuid}" }
  return 'none';
}
my ($size, $last) = (-1, '');
while (time - $t0 < 4) {
  my $s = -s $path // 0;
  if ($s != $size) {
    $size = $s;
    open my $f, '<', $path or next; my @l = <$f>; close $f;
    for my $l (reverse @l) {
      my $d = eval { decode_json($l) } or next; next unless $d->{uuid};
      my $c = $d->{message}{content}; my $k = $d->{type} . ($d->{attachment} ? "/$d->{attachment}{type}" : '') . (ref $c ? '[' . join(',', map { $_->{type} } @$c) . ']' : '');
      printf $o "  +%d ms %s %s\n", (time - $t0) * 1000, $k, $d->{uuid} if $d->{uuid} ne $last;
      $last = $d->{uuid}; last;
    }
  }
  sleep 0.01;
}
print $o "  end $last\n";
