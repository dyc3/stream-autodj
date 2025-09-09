#[macro_export]
macro_rules! set {
    ( $( $x:expr ),* ) => {
        {
            #[allow(unused_mut)]
            let mut s = ::std::collections::HashSet::new();
            $(
                s.insert($x);
            )*
            s
        }
    };
}

#[macro_export]
macro_rules! map {
    ( $( $x:expr => $y:expr ),* ) => {
        {
            let mut m = ::std::collections::HashMap::new();
            $(
                m.insert($x, $y);
            )*
            m
        }
    };
}
