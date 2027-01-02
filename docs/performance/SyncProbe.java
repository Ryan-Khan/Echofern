package io.github.ryankhan.echofern;
import java.util.*;
import static io.github.ryankhan.echofern.YtSync.*;
public final class SyncProbe {
  static List<Entry> items = new ArrayList<>();
  static List<Candidate> pool = new ArrayList<>();
  static long run(boolean indexed) {
    long start = System.nanoTime();
    List<MatchedRow> rows;
    if (indexed) rows = matchEntries(items, pool);
    else {
      rows = new ArrayList<>();
      for (Entry e : items) rows.add(chooseBest(e, pool));
    }
    long elapsed = System.nanoTime()-start;
    for(int i=0; i<items.size(); i++)
      if(rows.get(i).match != pool.get(i)) throw new AssertionError(i);
    return elapsed;
  }
  public static void main(String[] args) {
    for(int i=0; i<1001; i++){
      String title = "A Signal" + i;
      items.add(new Entry("v"+i,title,"Iris - Topic"));
      pool.add(new Candidate("s"+i, title,"Iris","",false,true));
    }
    run(false);run(true);
    long[] indexed=new long[7],full=new long[7];
    for(int i=0;i<7;i++){
      if (i%2==0) { indexed[i]=run(true); full[i]=run(false); }
      else {full[i]=run(false);indexed[i]=run(true);}
    }
    Arrays.sort(full);Arrays.sort(indexed);
    System.out.printf(Locale.ROOT,"Full median %.2f ms. Indexed median %.2f ms.%n",full[3]/1e6,indexed[3]/1e6);
  }
}
