{
  programs.pin-toolkit.settings."repo-remote-reads".allow = [
    { root = "/home/u/$\${y}"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    { root = "/home/u/\${x}"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    { root = "/home/u/'"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    { root = "/home/u/b\\s"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    { root = "/home/u/p\"q"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
    { root = "/home/u/ü/ä"; origin = "gitlab.example.com/g/a"; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
  ];
}
